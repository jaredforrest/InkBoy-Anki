#define INKBOY_GDEM_PLAYER 1
#define WS154_PANEL_GDEM0189T61 1

#include "display_preset/suite.h"

int main(int argc, char **argv)
{
    assert(argc == 2);
    return run_scenario(argv[1]);
}
