#include "gray_plan_parallel.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static gray_plan_t plan;
static uint8_t binary[GRAY_PIXELS/8], game[GAME_VIEW_MAX_BYTES];
static uint8_t b[GRAY_PIXELS/8], w[GRAY_PIXELS/8], fb[GRAY_PIXELS/8], fw[GRAY_PIXELS/8];
static uint32_t rng=0x1234567u;
static uint32_t rand32(void) { rng^=rng<<13; rng^=rng>>17; rng^=rng<<5; return rng; }
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC,&t); return t.tv_sec+t.tv_nsec*1e-9; }

static gray_history_t history[GRAY_PIXELS];

/* Device gameplay setup: adaptive defaults with history mode 3, paired scans, default holds. */
static void run(const char *name, int scroll, unsigned edits, int with_history) {
    memset(&plan,0,sizeof(plan)); memset(binary,0,sizeof(binary));
    plan.config=(gray_config_t)GRAY_CONFIG_DEFAULT;
    plan.adaptive=(gray_adaptive_t)GRAY_ADAPTIVE_DEFAULT;
    plan.adaptive_configured=true;
    plan.history=with_history ? history : NULL;
    plan.history_mode=with_history ? plan.adaptive.history_mode : 0;
    for(unsigned i=0;i<sizeof(game);i++) game[i]=(uint8_t)(rand32()&rand32());
    gray_plan_parallel_seed(&plan,binary);
    double target=0, mask=0, comp=0, t;
    const unsigned frames=600;
    for(unsigned f=0;f<frames;f++) {
        if(scroll) { memmove(game,game+40,sizeof(game)-40); for(unsigned i=0;i<40;i++) game[sizeof(game)-40+i]=(uint8_t)rand32(); }
        else for(unsigned e=0;e<edits;e++) game[rand32()%sizeof(game)]=(uint8_t)rand32();
        t=now();
        gray_plan_parallel_target(&plan,binary,game);
        target+=now()-t;
        /* Every row is now clean, so prepare_pair is the mask pass plus a row compare. */
        t=now();
        gray_plan_parallel_prepare_pair(&plan,binary,game,b,w,fb,fw,GRAY_HOLDS_DEFAULT);
        mask+=now()-t;
        t=now();
        gray_plan_parallel_complete_pair(&plan,b,w,fb,fw);
        comp+=now()-t;
    }
    printf("%s %.1f %.1f %.1f\n",name,target/frames*1e6,mask/frames*1e6,comp/frames*1e6);
}
int main(void) {
    gray_plan_parallel_init();
    run("static_sprite",0,6,1);
    run("busy",0,150,1);
    run("dense",0,1650,1);
    run("scrolling",1,0,1);
    run("dense_nohist",0,1650,0);
    return 0;
}
