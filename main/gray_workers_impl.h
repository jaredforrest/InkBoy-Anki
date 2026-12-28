#pragma once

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
    inkboy_gray_parallel_run(&ctx->policy, job, begin, end, result);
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
