#pragma once

static void sparse_delivery(unsigned step, int pair) {
    memset(b, 0xa5, sizeof(b));
    memset(w, 0xa5, sizeof(w));
    memset(fb, 0xa5, sizeof(fb));
    memset(fw, 0xa5, sizeof(fw));
    memset(rb, 0x5a, sizeof(rb));
    memset(rw, 0x5a, sizeof(rw));
    memset(rfb, 0x5a, sizeof(rfb));
    memset(rfw, 0x5a, sizeof(rfw));
    unsigned hold = valid_hold(step), rc, nc;
    if (pair) {
        rc = gray_plan_prepare_pair(&old_plan, binary, NULL, rb, rw, rfb, rfw, hold);
        nc = gray_plan_parallel_prepare_pair(&new_plan, binary, NULL, b, w, fb, fw, hold);
    } else {
        rc = gray_plan_prepare(&old_plan, binary, NULL, rb, rw);
        nc = gray_plan_parallel_prepare(&new_plan, binary, NULL, b, w);
    }
    compare_masks(step, nc, rc, pair, pair);
    if (pair) {
        gray_plan_complete_pair(&old_plan, rb, rw, rfb, rfw);
        new_complete(b, w, fb, fw);
    } else {
        gray_plan_complete(&old_plan, rb, rw);
        new_complete(b, w, NULL, NULL);
    }
    compare(step);
}
/* Settled panel with isolated changes: whole mask words are inactive before, during and after. */
static void sparse_workload(unsigned base) {
    static const unsigned bytes[] = {0,    1,    2,    3,    4,    2498, 2499, 2500,
                                     2501, 2503, 2504, 4996, 4997, 4998, 4999, 1234};
    memset(&old_plan, 0, sizeof(old_plan));
    memset(&new_plan, 0, sizeof(new_plan));
    memset(old_history, 0, sizeof(old_history));
    memset(new_history, 0, sizeof(new_history));
    memset(binary, 0, sizeof(binary));
    old_plan.history = old_history;
    new_plan.history = new_history;
    init_config(base % 5);
    gray_plan_seed(&old_plan, binary);
    gray_plan_parallel_seed(&new_plan, binary);
    for (unsigned round = 0; round < 2 * sizeof(bytes) / sizeof(bytes[0]); round++) {
        unsigned byte = bytes[round % (sizeof(bytes) / sizeof(bytes[0]))];
        binary[byte] ^= (uint8_t)(1u << (round % 8));
        if (round % 3 == 0)
            binary[(byte + 7) % sizeof(binary)] ^= 0x10;
        for (unsigned settle = 0; settle < GRAY_DOSE_MAX + 3; settle++)
            sparse_delivery(base + round * 20 + settle, (round + settle) & 1);
        if (round % 4 == 1) {
            binary[byte] ^= (uint8_t)(1u << (round % 8));
            sparse_delivery(base + round * 20 + 19, 1);
        }
    }
    for (unsigned i = 0; i < 4; i++)
        sparse_delivery(base + 900 + i, i & 1);
}
