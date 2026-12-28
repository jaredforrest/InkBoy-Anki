/* Pinned upstream differential harness, using the Rust range worker. */
#include "gray_plan_parallel.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "gray_parallel/comparison.h"
#include "gray_parallel/layout.h"
#include "gray_parallel/routes.h"
#include "gray_parallel/boundary.h"
#include "gray_parallel/completion.h"
#include "gray_parallel/pixel_states.h"
#include "gray_parallel/retarget.h"
#include "gray_parallel/sparse.h"
#include "gray_parallel/randomized.h"

static void run_suite(unsigned phase) {
    old_plan.history = old_history;
    new_plan.history = new_history;
    init_config(0);
    for (unsigned i = 0; i < sizeof(binary); i++)
        binary[i] = (uint8_t)rand32();
    for (unsigned i = 0; i < sizeof(game); i++)
        game[i] = (uint8_t)rand32();
    gray_plan_seed(&old_plan, binary);
    gray_plan_parallel_seed(&new_plan, binary);
    compare(0);

    /* Exercise one settled L-K-L return and all four interrupted routes with
     * non-neutral adaptive settings, then verify that the relevant counters
     * actually advance in both implementations. */
    history_route(0, 2, 0, 1, 1); /* completed L-K-L */
    history_route(1, 2, 0, 0, 2); /* interrupted L-K-L */
    history_route(2, 1, 0, 0, 2); /* interrupted D-K-D */
    history_route(3, 1, 3, 0, 2); /* interrupted D-W-D */
    history_route(4, 2, 3, 0, 2); /* interrupted L-W-L */
    history_route(5, 1, 2, 1, 1); /* completed D-L-D */
    history_route(6, 2, 1, 1, 1); /* completed L-D-L */
    history_route(7, 1, 2, 0, 2); /* interrupted D-L-D */
    history_route(8, 2, 1, 0, 2); /* interrupted L-D-L */

    exhaustive_completion();
    boundary_workload(780);

    memset(&old_plan, 0, sizeof(old_plan));
    memset(&new_plan, 0, sizeof(new_plan));
    memset(old_history, 0, sizeof(old_history));
    memset(new_history, 0, sizeof(new_history));
    old_plan.history = old_history;
    new_plan.history = new_history;
    init_config(0);
    for (unsigned i = 0; i < sizeof(binary); i++)
        binary[i] = (uint8_t)rand32();
    for (unsigned i = 0; i < sizeof(game); i++)
        game[i] = (uint8_t)rand32();
    gray_plan_seed(&old_plan, binary);
    gray_plan_parallel_seed(&new_plan, binary);
    compare(899);

    const unsigned steps = 850;
    for (unsigned step = 1; step <= steps; step++) {
        vary_policy(step);
        random_action(step);
        compare(step);
    }
    sparse_workload(5000 + phase * 1000);
    printf("equivalent phase %u across %u deterministic operations (seed 0x91e10da5)\n", phase,
           steps);
}

/* A begun completion left unjoined must be joined by the next planner call, not raced. */
static void implicit_join(unsigned step) {
    for (unsigned i = 0; i < sizeof(binary); i++)
        binary[i] ^= (uint8_t)rand32();
    unsigned rc = gray_plan_prepare(&old_plan, binary, NULL, rb, rw);
    unsigned nc = gray_plan_parallel_prepare(&new_plan, binary, NULL, b, w);
    compare_masks(step, nc, rc, 0, 0);
    gray_plan_complete(&old_plan, rb, rw);
    if (!gray_plan_parallel_complete_begin(&new_plan, b, w, NULL, NULL))
        fail(step, "async begin refused", 0);
    rc = gray_plan_masks(&old_plan, rb, rw);
    nc = gray_plan_parallel_masks(&new_plan, b, w);
    compare_masks(step + 1, nc, rc, 0, 0);
    compare(step + 1);
}
#ifdef GRAY_PLAN_PARALLEL_HOST_THREADS
static int check_worker_cycles(void) {
    for (unsigned cycle = 0; cycle < 20; cycle++) {
        if (!gray_plan_parallel_init() || !gray_plan_parallel_active()) {
            fprintf(stderr, "parallel worker reinit failed at cycle %u\n", cycle);
            return 6;
        }
        boundary_workload(2000 + cycle * 10);
        gray_plan_parallel_deinit();
        if (gray_plan_parallel_active()) {
            fprintf(stderr, "parallel worker teardown failed at cycle %u\n", cycle);
            return 7;
        }
        boundary_workload(2005 + cycle * 10); /* Serial fallback without context. */
    }
    return 0;
}
#endif

static int check_initialized_plan(void) {
    if (!gray_plan_parallel_init()) {
        fprintf(stderr, "parallel repeated init failed\n");
        return 4;
    }
    run_suite(1); /* Initialized path, with simultaneous row workers in pthread mode. */
    variable_layout_workload(740);
    if (!async_used) {
        fprintf(stderr, "asynchronous completion never ran\n");
        return 11;
    }
    exhaustive_retarget();
    exhaustive_masks();
    async_always = 1;
    exhaustive_completion();
    boundary_workload(3000);
    async_always = 0;
    implicit_join(3100);
    return 0;
}

int main(void) {
    run_suite(0); /* Serial fallback before optional worker/cache initialization. */
    variable_layout_workload(720);
    if (!gray_plan_parallel_init()) {
        fprintf(stderr, "parallel init failed\n");
        return 2;
    }
#ifdef GRAY_PLAN_PARALLEL_HOST_THREADS
    if (!gray_plan_parallel_active()) {
        fprintf(stderr, "parallel workers not active after init\n");
        return 3;
    }
#endif
    int status = check_initialized_plan();
    if (status)
        return status;
    gray_plan_parallel_deinit();
#ifdef GRAY_PLAN_PARALLEL_HOST_THREADS
    if (gray_plan_parallel_active()) {
        fprintf(stderr, "parallel workers active after deinit\n");
        return 5;
    }
#endif
    run_suite(2); /* Fallback after worker/cache teardown. */
#ifdef GRAY_PLAN_PARALLEL_HOST_THREADS
    int cycle_status = check_worker_cycles();
    if (cycle_status)
        return cycle_status;
#endif
    if (!gray_plan_parallel_init()) {
        fprintf(stderr, "parallel second init failed\n");
        return 8;
    }
#ifdef GRAY_PLAN_PARALLEL_HOST_THREADS
    if (!gray_plan_parallel_active()) {
        fprintf(stderr, "parallel second worker init failed\n");
        return 9;
    }
#endif
    run_suite(3); /* Recreated workers and cache. */
    gray_plan_parallel_deinit();
#ifdef GRAY_PLAN_PARALLEL_HOST_THREADS
    if (gray_plan_parallel_active()) {
        fprintf(stderr, "parallel workers survived second deinit\n");
        return 10;
    }
#endif
    run_suite(4); /* Repeated fallback after second teardown. */
    return 0;
}
