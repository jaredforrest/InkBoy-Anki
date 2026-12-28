#include "display_preset/suite.h"

int main(int argc, char **argv)
{
    assert(argc == 2);
    return run_scenario(argv[1]);
}
