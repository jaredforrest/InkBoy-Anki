#include <assert.h>
#include <string.h>
#include "game_view.h"

int main(void)
{
    uint8_t image[9000] = {0}, panel[5000] = {0}, second[5000] = {0};
    game_view_reset();
    assert(game_view_prepare_gray(image, panel) == 180);
    assert(game_view_convert_fast(image, panel) == 180);
    for (unsigned i = 10 * 25; i < 190 * 25; ++i) assert(panel[i] == 255);
    assert(game_view_convert_fast(image, panel) == 0);
    assert(game_view_convert_fast(image, second) == 180);
    assert(game_view_convert_fast(image, second) == 0);
    game_view_t shifted = GAME_VIEW_FILL;
    shifted.y = 0;
    assert(game_view_convert_fast_view(image, second, shifted) == 180);
    assert(game_view_convert_fast_view(image, second, shifted) == 0);
    shifted.height = 181;
    assert(game_view_convert_fast_view(image, second, shifted) == 0);
    image[0] = 255;
    assert(game_view_convert_fast(image, panel) == 180);
    assert(game_view_convert_fast(image, panel) == 0);
    image[50] = 255;
    assert(game_view_convert_fast(image, panel) == 1);
}
