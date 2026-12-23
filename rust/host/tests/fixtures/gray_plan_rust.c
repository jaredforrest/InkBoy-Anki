/* Differential test: compile the pinned upstream C implementation under
 * reference symbols, then exercise the Rust production ABI on identical inputs. */
#define gray_plan_seed reference_seed
#define gray_plan_target reference_target
#define gray_plan_masks reference_masks
#define gray_plan_prepare reference_prepare
#define gray_plan_prepare_pair reference_prepare_pair
#define gray_plan_complete reference_complete
#define gray_plan_complete_pair reference_complete_pair
#include "gray_plan.c"
#undef gray_plan_seed
#undef gray_plan_target
#undef gray_plan_masks
#undef gray_plan_prepare
#undef gray_plan_prepare_pair
#undef gray_plan_complete
#undef gray_plan_complete_pair
#include <stdlib.h>
#include <assert.h>
extern void gray_plan_seed(gray_plan_t *,const uint8_t *);
extern unsigned gray_plan_prepare_pair(gray_plan_t *,const uint8_t *,const uint8_t *,uint8_t *,uint8_t *,uint8_t *,uint8_t *,unsigned);
extern void gray_plan_complete_pair(gray_plan_t *,const uint8_t *,const uint8_t *,const uint8_t *,const uint8_t *);

static uint32_t random_state = 754621;
static uint32_t next_random(void) { random_state ^= random_state << 13; random_state ^= random_state >> 17; random_state ^= random_state << 5; return random_state; }
static void identical(const gray_plan_t *a, const gray_plan_t *b)
{
    assert(!memcmp(a->pixel,b->pixel,sizeof(a->pixel)));
    assert(!memcmp(a->active,b->active,sizeof(a->active)));
    assert(!memcmp(a->weak_wl,b->weak_wl,sizeof(a->weak_wl)));
    assert(!memcmp(a->previous_binary,b->previous_binary,sizeof(a->previous_binary)));
    assert(!memcmp(a->previous_game,b->previous_game,sizeof(a->previous_game)));
    assert(!memcmp(a->history,b->history,GRAY_PIXELS*sizeof(*a->history)));
    assert(a->pending==b->pending && a->history_returns==b->history_returns && a->history_reversals==b->history_reversals);
}
int main(void)
{
    gray_plan_t *a=calloc(1,sizeof(*a)),*b=calloc(1,sizeof(*b));
    assert(a && b);a->history=calloc(GRAY_PIXELS,sizeof(*a->history));b->history=calloc(GRAY_PIXELS,sizeof(*b->history));
    assert(a->history && b->history);
    static uint8_t binary[5000],game[GAME_VIEW_MAX_BYTES],masks[2][4][5000];
    a->config=b->config=(gray_config_t)GRAY_CONFIG_DEFAULT;
    a->adaptive=b->adaptive=(gray_adaptive_t)GRAY_ADAPTIVE_DEFAULT;
    a->adaptive.weak_wl=b->adaptive.weak_wl=1;
    a->adaptive.return_delta[4]=b->adaptive.return_delta[4]=-1;
    a->adaptive.reverse_percent[5]=b->adaptive.reverse_percent[5]=175;
    a->adaptive_configured=b->adaptive_configured=true;a->history_mode=b->history_mode=3;
    reference_seed(a,binary);gray_plan_seed(b,binary);identical(a,b);
    for(unsigned frame=0;frame<240;++frame){
        unsigned phase=frame/30;
        game_view_t views[]={GAME_VIEW_CLASSIC,GAME_VIEW_FILL,GAME_VIEW_FULL};
        a->view=b->view=views[phase%3];
        if(frame%7==0)for(unsigned i=0;i<5000;++i)binary[i]=next_random();
        if(frame%5==0)for(unsigned i=0;i<sizeof(game);++i)game[i]=next_random();
        const uint8_t *image=phase%4==3?NULL:game;
        unsigned hold=GRAY_HOLD_DIAGONAL|(next_random()&0xffff);
        unsigned count=reference_prepare_pair(a,binary,image,masks[0][0],masks[0][1],masks[0][2],masks[0][3],hold);
        assert(gray_plan_prepare_pair(b,binary,image,masks[1][0],masks[1][1],masks[1][2],masks[1][3],hold)==count);
        identical(a,b);assert(!memcmp(masks[0],masks[1],sizeof(masks[0])));
        if(frame%3==0) for(unsigned scan=0;scan<4;scan++) for(unsigned i=0;i<5000;i++) masks[0][scan][i]&=next_random();
        reference_complete_pair(a,masks[0][0],masks[0][1],masks[0][2],masks[0][3]);
        gray_plan_complete_pair(b,masks[0][0],masks[0][1],masks[0][2],masks[0][3]);
        identical(a,b);
    }
    free(a->history);free(b->history);free(a);free(b);
    return 0;
}
