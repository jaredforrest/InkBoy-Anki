/* Worker scheduling from the pinned esp32-ws154 component. Pixel computation is Rust. */
#include "gray_plan_parallel.h"
#include <string.h>
#include <stdlib.h>
#ifdef ESP_PLATFORM
#include "esp_heap_caps.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "freertos/semphr.h"
#elif defined(GRAY_PLAN_PARALLEL_HOST_THREADS)
#include <pthread.h>
#endif

#define GRAY_PARALLEL_SPLIT_ROW 100u

/* Policy and counters are copied to internal task memory for the pixel walk; read/modify/write
 * on the PSRAM planner's bitfields is too slow on dense updates. */
typedef struct {
    gray_config_t config;
    gray_adaptive_t adaptive;
    bool adaptive_configured, weak_enabled;
    unsigned origin_targets; /* bit t: a settled retarget to shade t records its origin */
    /* budget[1] is budget[0] already rescaled for an interrupted transition. */
    uint8_t budget[2][193][4], scaled[GRAY_ROUTES+1][GRAY_DOSE_MAX+1];
} target_policy_t;

typedef struct {
    int pending_delta;
    unsigned returns, reversals, active_count;
} parallel_result_t;

typedef struct {
    gray_plan_t *plan;
    const uint8_t *binary, *game;
    const uint8_t *follow_black_in, *follow_white_in;
    uint8_t *black_out, *white_out, *follow_black_out, *follow_white_out;
    const uint8_t *black_in, *white_in;
    unsigned hold_mask;
    bool do_target, do_masks, do_complete;
} parallel_job_t;

typedef struct gray_parallel_context gray_parallel_context_t;
typedef struct {
    gray_parallel_context_t *ctx;
    unsigned begin, end;
    parallel_result_t result;
#ifdef ESP_PLATFORM
    SemaphoreHandle_t start, done;
    TaskHandle_t task;
#elif defined(GRAY_PLAN_PARALLEL_HOST_THREADS)
    pthread_t thread;
    bool started;
#endif
} parallel_worker_t;

struct gray_parallel_context {
    target_policy_t policy;
    bool policy_valid;
    uint8_t pulse[4][193][GRAY_DOSE_MAX+1];
    parallel_job_t job;
    /* second (rows 100-199, core 1) serves every job; first (rows 0-99, core 0) only async completion. */
    parallel_worker_t first, second;
    bool async_pending;
};
static gray_parallel_context_t *parallel_context;
static gray_plan_parallel_config_t parallel_config=GRAY_PLAN_PARALLEL_CONFIG_DEFAULT;
#ifndef ESP_PLATFORM
bool gray_plan_parallel_host_init_fails;
#endif

extern void inkboy_gray_parallel_build(target_policy_t *policy, const gray_plan_t *plan);
extern void inkboy_gray_parallel_run(const target_policy_t *policy, const uint8_t *pulse,
                                    const parallel_job_t *job, unsigned begin, unsigned end,
                                    parallel_result_t *result);

static void ensure_policy(gray_parallel_context_t *ctx, const gray_plan_t *p)
{
    target_policy_t *policy=&ctx->policy;
    if(!ctx->policy_valid || memcmp(&policy->config,&p->config,sizeof(p->config)) ||
       memcmp(&policy->adaptive,&p->adaptive,sizeof(p->adaptive)) ||
       policy->adaptive_configured!=p->adaptive_configured) {
        inkboy_gray_parallel_build(policy,p);
        ctx->policy_valid=true;
    }
}

static void run_range(const gray_parallel_context_t *ctx, const parallel_job_t *job,
                      unsigned begin, unsigned end, parallel_result_t *result)
{
    inkboy_gray_parallel_run(&ctx->policy, &ctx->pulse[0][0][0], job, begin, end, result);
}

#ifdef ESP_PLATFORM
static void parallel_worker(void *arg)
{
    parallel_worker_t *w=arg;
    for(;;) {
        xSemaphoreTake(w->start,portMAX_DELAY);
        run_range(w->ctx,&w->ctx->job,w->begin,w->end,&w->result);
        xSemaphoreGive(w->done);
    }
}

static void worker_delete(parallel_worker_t *w)
{
    if(w->task) vTaskDelete(w->task);
    if(w->start) vSemaphoreDelete(w->start);
    if(w->done) vSemaphoreDelete(w->done);
    w->task=NULL; w->start=w->done=NULL;
}

static bool worker_create(parallel_worker_t *w, const char *name, UBaseType_t priority, BaseType_t core)
{
    w->start=xSemaphoreCreateBinary();
    w->done=xSemaphoreCreateBinary();
    w->task=NULL;
    if(w->start && w->done &&
       xTaskCreatePinnedToCore(parallel_worker,name,parallel_config.stack_bytes,
                               w,priority,&w->task,core)==pdPASS) return true;
    worker_delete(w);
    return false;
}
#elif defined(GRAY_PLAN_PARALLEL_HOST_THREADS)
static void *parallel_host_worker(void *arg)
{
    parallel_worker_t *w=arg;
    run_range(w->ctx,&w->ctx->job,w->begin,w->end,&w->result);
    return NULL;
}

static void host_start(parallel_worker_t *w)
{
    w->started=pthread_create(&w->thread,NULL,parallel_host_worker,w)==0;
}

static void host_join(parallel_worker_t *w)
{
    if(w->started) pthread_join(w->thread,NULL);
    else run_range(w->ctx,&w->ctx->job,w->begin,w->end,&w->result);
    w->started=false;
}
#endif

bool gray_plan_parallel_configure(const gray_plan_parallel_config_t *config)
{
    if(parallel_context) return false;
    parallel_config=config ? *config : (gray_plan_parallel_config_t)GRAY_PLAN_PARALLEL_CONFIG_DEFAULT;
    return true;
}

bool gray_plan_parallel_init(void)
{
    if(parallel_context) return true;
#ifdef ESP_PLATFORM
    gray_parallel_context_t *ctx=heap_caps_malloc(sizeof(*ctx),MALLOC_CAP_INTERNAL|MALLOC_CAP_8BIT);
#else
    gray_parallel_context_t *ctx=gray_plan_parallel_host_init_fails ? NULL : malloc(sizeof(*ctx));
#endif
    if(!ctx) return false;
    ctx->policy_valid=false;
    ctx->async_pending=false;
    ctx->first=(parallel_worker_t){.ctx=ctx,.begin=0,.end=GRAY_PARALLEL_SPLIT_ROW};
    ctx->second=(parallel_worker_t){.ctx=ctx,.begin=GRAY_PARALLEL_SPLIT_ROW,.end=200};
    for(int target=0;target<4;++target)
        for(int level=0;level<=192;++level)
            for(int n=1;n<=(int)GRAY_DOSE_MAX;++n)
                ctx->pulse[target][level][n]=(uint8_t)(level+(target*64-level)/n);
#ifdef ESP_PLATFORM
    if(!worker_create(&ctx->second,"gray_parallel",parallel_config.split_priority,parallel_config.split_core)) {
        heap_caps_free(ctx);
        return false;
    }
    (void)worker_create(&ctx->first,"gray_complete",parallel_config.complete_priority,parallel_config.complete_core);
#endif
    parallel_context=ctx;
    return true;
}

void gray_plan_parallel_deinit(void)
{
    gray_plan_parallel_complete_join();
    gray_parallel_context_t *ctx=parallel_context;
    parallel_context=NULL;
    if(!ctx) return;
#ifdef ESP_PLATFORM
    worker_delete(&ctx->first);
    worker_delete(&ctx->second);
    heap_caps_free(ctx);
#else
    free(ctx);
#endif
}

size_t gray_plan_parallel_acceleration_bytes(void)
{
    return parallel_context ? sizeof(*parallel_context) : 0;
}

bool gray_plan_parallel_active(void)
{
#ifdef ESP_PLATFORM
    return parallel_context!=NULL;
#elif defined(GRAY_PLAN_PARALLEL_HOST_THREADS)
    return parallel_context!=NULL;
#else
    return false;
#endif
}

static unsigned apply_results(const parallel_job_t *job, const parallel_result_t *first,
                              const parallel_result_t *second)
{
    gray_plan_t *p=job->plan;
    if(job->do_target || job->do_complete)
        p->pending+=(unsigned)(first->pending_delta+second->pending_delta);
    if(job->do_target) {
        p->history_returns+=first->returns+second->returns;
        p->history_reversals+=first->reversals+second->reversals;
    }
    if(job->do_target) {
        p->had_game=job->game!=NULL;
        if(job->game) p->had_view=game_view_or_classic(p->view);
    }
    return first->active_count+second->active_count;
}

static unsigned dispatch(parallel_job_t job)
{
    gray_plan_parallel_complete_join();
    gray_parallel_context_t *ctx=parallel_context;
    ctx->job=job;
    if(job.do_target) ensure_policy(ctx,job.plan);
    parallel_result_t main_result;
#ifdef ESP_PLATFORM
    xSemaphoreGive(ctx->second.start);
    run_range(ctx,&ctx->job,0,GRAY_PARALLEL_SPLIT_ROW,&main_result);
    xSemaphoreTake(ctx->second.done,portMAX_DELAY);
#elif defined(GRAY_PLAN_PARALLEL_HOST_THREADS)
    host_start(&ctx->second);
    run_range(ctx,&ctx->job,0,GRAY_PARALLEL_SPLIT_ROW,&main_result);
    host_join(&ctx->second);
#else
    run_range(ctx,&ctx->job,0,GRAY_PARALLEL_SPLIT_ROW,&main_result);
    run_range(ctx,&ctx->job,GRAY_PARALLEL_SPLIT_ROW,200,&ctx->second.result);
#endif
    unsigned active=apply_results(&ctx->job,&main_result,&ctx->second.result);
    return active;
}

bool gray_plan_parallel_complete_begin(gray_plan_t *p, const uint8_t *black, const uint8_t *white,
                                       const uint8_t *follow_black, const uint8_t *follow_white)
{
    gray_parallel_context_t *ctx=parallel_context;
#ifdef ESP_PLATFORM
    if(!ctx || !ctx->first.task || uxTaskPriorityGet(NULL)<=parallel_config.complete_priority) return false;
#else
    if(!ctx) return false;
#endif
    gray_plan_parallel_complete_join();
    ctx->job=(parallel_job_t){.plan=p,.black_in=black,.white_in=white,.follow_black_in=follow_black,
                              .follow_white_in=follow_white,.do_complete=true};
    ctx->async_pending=true;
#ifdef ESP_PLATFORM
    xSemaphoreGive(ctx->first.start);
    xSemaphoreGive(ctx->second.start);
#elif defined(GRAY_PLAN_PARALLEL_HOST_THREADS)
    host_start(&ctx->first);
    host_start(&ctx->second);
#endif
    return true;
}

void gray_plan_parallel_complete_join(void)
{
    gray_parallel_context_t *ctx=parallel_context;
    if(!ctx || !ctx->async_pending) return;
#ifdef ESP_PLATFORM
    xSemaphoreTake(ctx->first.done,portMAX_DELAY);
    xSemaphoreTake(ctx->second.done,portMAX_DELAY);
#elif defined(GRAY_PLAN_PARALLEL_HOST_THREADS)
    host_join(&ctx->first);
    host_join(&ctx->second);
#else
    run_range(ctx,&ctx->job,ctx->first.begin,ctx->first.end,&ctx->first.result);
    run_range(ctx,&ctx->job,ctx->second.begin,ctx->second.end,&ctx->second.result);
#endif
    ctx->async_pending=false;
    (void)apply_results(&ctx->job,&ctx->first.result,&ctx->second.result);
}

void gray_plan_parallel_seed(gray_plan_t *p, const uint8_t *binary)
{
    gray_plan_parallel_complete_join();
    gray_plan_seed(p,binary);
}

void gray_plan_parallel_target(gray_plan_t *p, const uint8_t *binary, const uint8_t *game)
{
    if(!parallel_context) { gray_plan_target(p,binary,game); return; }
    (void)dispatch((parallel_job_t){.plan=p,.binary=binary,.game=game,.do_target=true});
}

unsigned gray_plan_parallel_masks(const gray_plan_t *p, uint8_t *black, uint8_t *white)
{
    if(!parallel_context) return gray_plan_masks(p,black,white);
    return dispatch((parallel_job_t){.plan=(gray_plan_t *)p,.black_out=black,.white_out=white,
                              .hold_mask=GRAY_HOLD_ALL,.do_masks=true});
}

unsigned gray_plan_parallel_prepare(gray_plan_t *p, const uint8_t *binary, const uint8_t *game,
                             uint8_t *black, uint8_t *white)
{
    if(!parallel_context) return gray_plan_prepare(p,binary,game,black,white);
    return dispatch((parallel_job_t){.plan=p,.binary=binary,.game=game,.black_out=black,
                              .white_out=white,.hold_mask=GRAY_HOLD_ALL,
                              .do_target=true,.do_masks=true});
}

unsigned gray_plan_parallel_prepare_pair(gray_plan_t *p, const uint8_t *binary, const uint8_t *game,
                                  uint8_t *black, uint8_t *white, uint8_t *follow_black,
                                  uint8_t *follow_white, unsigned hold_mask)
{
    if(!parallel_context) return gray_plan_prepare_pair(p,binary,game,black,white,follow_black,follow_white,hold_mask);
    return dispatch((parallel_job_t){.plan=p,.binary=binary,.game=game,.black_out=black,
                              .white_out=white,.follow_black_out=follow_black,
                              .follow_white_out=follow_white,.hold_mask=hold_mask,
                              .do_target=true,.do_masks=true});
}

void gray_plan_parallel_complete(gray_plan_t *p, const uint8_t *black, const uint8_t *white)
{
    if(!parallel_context) { gray_plan_complete(p,black,white); return; }
    (void)dispatch((parallel_job_t){.plan=p,.black_in=black,.white_in=white,.do_complete=true});
}

void gray_plan_parallel_complete_pair(gray_plan_t *p, const uint8_t *black, const uint8_t *white,
                               const uint8_t *follow_black, const uint8_t *follow_white)
{
    if(!parallel_context) { gray_plan_complete_pair(p,black,white,follow_black,follow_white); return; }
    (void)dispatch((parallel_job_t){.plan=p,.black_in=black,.white_in=white,
                              .follow_black_in=follow_black,.follow_white_in=follow_white,
                              .do_complete=true});
}
