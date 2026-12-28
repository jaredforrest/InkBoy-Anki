#pragma once

static void calibration_put(unsigned x, unsigned y, unsigned shade) {
    uint8_t *p = &calibration_pixels[(y * 160 + x) / 4];
    unsigned shift = 2 * (x & 3);
    *p = (*p & ~(3u << shift)) | ((3u - shade) << shift);
}

static unsigned calibration_shade(unsigned phase, unsigned columns, unsigned col, unsigned row) {
    static const unsigned source[8] = {W, W, K, K, D, L, D, L};
    static const unsigned target[8] = {D, L, D, L, L, D, D, L};
    if (col < 4)
        return col;
    if (phase == 0)
        return source[row];
    if (row < 6)
        return col - 4 < columns ? target[row] : source[row];
    if (phase == 1)
        return source[row];
    unsigned via = row == 6 ? K : W;
    if (phase == 2)
        return via;
    return col - 4 < columns ? target[row] : via;
}
/* The four left columns stay as settled references. Other columns are staged
 * independently so a single global planner configuration can serve each dose. */
static void calibration_paint(unsigned phase, unsigned columns) {
    for (unsigned y = 0; y < 144; ++y)
        for (unsigned x = 0; x < 160; ++x) {
            calibration_put(x, y, calibration_shade(phase, columns, x / 16, y / 18));
        }
}

static unsigned matched_shade(unsigned phase, unsigned col, unsigned row) {
    static const unsigned source[8] = {W, W, D, L, D, L, D, L};
    static const unsigned target[8] = {D, L, D, L, L, D, D, L};
    static const unsigned via[8] = {W, W, W, K, D, L, K, W};
    static const bool test[6] = {true, false, false, true, true, false};
    if (col < 4)
        return col;
    if (!test[col - 4])
        return target[row];
    if (phase == 0)
        return source[row];
    if (phase == 1)
        return via[row];
    return target[row];
}
/* Matched controls remain at their black-origin destination throughout the
 * test. Test columns follow the requested source and return histories. */
static void calibration_matched_paint(unsigned phase) {
    for (unsigned y = 0; y < 144; ++y)
        for (unsigned x = 0; x < 160; ++x) {
            calibration_put(x, y, matched_shade(phase, x / 16, y / 18));
        }
}
