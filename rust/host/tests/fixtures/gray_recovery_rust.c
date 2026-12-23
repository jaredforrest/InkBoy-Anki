#define gray_recovery_create reference_create
#define gray_recovery_frame reference_frame
#define gray_recovery_destroy reference_destroy
#include "gray_recovery.c"
#undef gray_recovery_create
#undef gray_recovery_frame
#undef gray_recovery_destroy
#include <assert.h>
#include <stdlib.h>
extern gray_recovery_t *gray_recovery_create(const uint8_t *, const gray_recovery_tuning_t *, bool);
extern bool gray_recovery_frame(gray_recovery_t *, uint8_t *);
extern void gray_recovery_destroy(gray_recovery_t *);

static gray_doses_t last;
void fast_display_set_gray_doses(gray_doses_t d) { last=d; }
static uint8_t input[GRAY_RECOVERY_BYTES],a[GRAY_RECOVERY_BYTES],b[GRAY_RECOVERY_BYTES];
static uint8_t masks[4][GRAY_RECOVERY_BYTES];
static bool valid[4];
static uint32_t rng=421572;
static uint32_t random_value(void){rng^=rng<<13;rng^=rng>>17;rng^=rng<<5;return rng;}
static void mutate(unsigned frame)
{
    if(frame%150==0){memset(input,(frame/150)%2?0x55:0xaa,sizeof(input));return;}
    if(frame%300==125){memset(input,0xff,sizeof(input));return;}
    if(frame%300==140){memset(input,0x55,sizeof(input));return;}
    if(frame%45<18){
        unsigned x=(frame%45)*2, y=(frame/45)%120;
        for(unsigned row=y;row<y+16;row++)for(unsigned col=x%35;col<x%35+4;col++)
            input[row*40+col]=(uint8_t)random_value();
    }
}
int main(void)
{
    for(unsigned variant=0;variant<8;variant++){
        memset(input,0x55,sizeof(input));
        gray_recovery_tuning_t tuning=*gray_recovery_quality();
        tuning.tile_edge=variant&1?8:16;tuning.keep_paths=(variant&2)!=0;
        tuning.groups=2u<<(variant%4);tuning.black_pulses=4;
        gray_recovery_t *reference=reference_create(input,&tuning,variant&4);
        gray_recovery_t *rust=gray_recovery_create(input,&tuning,variant&4);
        assert(reference&&rust);
        unsigned launches=0;
        for(unsigned frame=0;frame<600;frame++){
            mutate(frame);memcpy(a,input,sizeof(a));memcpy(b,input,sizeof(b));
            bool first=reference_frame(reference,a);
            const uint8_t *reference_masks[]={last.launched,last.released,last.returning[0],last.returning[1]};
            for(unsigned i=0;i<4;i++){valid[i]=reference_masks[i]!=NULL;if(valid[i])memcpy(masks[i],reference_masks[i],GRAY_RECOVERY_BYTES);}
            bool second=gray_recovery_frame(rust,b);
            assert(first==second);launches+=first;assert(!memcmp(a,b,sizeof(a)));
            const uint8_t *rust_masks[]={last.launched,last.released,last.returning[0],last.returning[1]};
            for(unsigned i=0;i<4;i++){
                assert(valid[i]==(rust_masks[i]!=NULL));
                if(valid[i])assert(!memcmp(masks[i],rust_masks[i],GRAY_RECOVERY_BYTES));
            }
            assert(last.black==tuning.black_pulses&&last.light_halves==tuning.light_halves&&last.dark_halves==tuning.dark_halves);
        }
        assert(launches>0);
        reference_destroy(reference);gray_recovery_destroy(rust);
    }
    return 0;
}
