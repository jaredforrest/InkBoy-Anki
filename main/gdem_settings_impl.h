#pragma once

typedef struct {
    unsigned bd, bl, wd, wl, dl, ld, holds, span;
    int dkd, lwl, dwd, lkl;
    bool deltas;
} calibration_args_t;
static bool valid_dose(unsigned n) { return n >= 1 && n <= GRAY_DOSE_MAX; }
static bool valid_delta(int n) { return n >= -3 && n <= 3; }
static bool valid_calibration(const calibration_args_t *args, bool matched) {
    return (!matched || args->span == 0) && args->span <= 2 && gray_hold_valid(args->holds) &&
           valid_dose(args->bd) && valid_dose(args->bl) && valid_dose(args->wd) &&
           valid_dose(args->wl) && valid_dose(args->dl) && valid_dose(args->ld) &&
           valid_delta(args->dkd) && valid_delta(args->lwl) && valid_delta(args->dwd) &&
           valid_delta(args->lkl);
}
static bool parse_calibration(const char *input, calibration_args_t *args, bool matched) {
    int consumed = 0;
    char extra;
    int fields = sscanf(input, " %u %u %u %u %u %u %u %u %n", &args->bd, &args->bl, &args->wd,
                        &args->wl, &args->dl, &args->ld, &args->holds, &args->span, &consumed);
    if (fields == 8 && input[consumed]) {
        int n = matched ? sscanf(input + consumed, "%d %d %d %d %c", &args->dkd, &args->lwl,
                                 &args->dwd, &args->lkl, &extra)
                        : 0;
        if (n != 4)
            fields = 0;
        else
            fields = 12;
    }
    args->deltas = matched && fields == 12;
    return (fields == 8 || args->deltas) && valid_calibration(args, matched);
}
static esp_err_t configure_calibration(gray_config_t *base, gray_adaptive_t *adaptive,
                                       const calibration_args_t *args, bool matched) {
    base->dose[K][D] = args->bd;
    base->dose[K][L] = args->bl;
    base->dose[W][D] = args->wd;
    base->dose[W][L] = args->wl;
    base->dose[D][L] = args->dl;
    base->dose[L][D] = args->ld;
    esp_err_t error = fast_display_set_gray_config(base);
    if (!error)
        error = fast_display_set_gray_holds(args->holds);
    if (args->deltas) {
        adaptive->return_delta[GRAY_ROUTE_DKD] = args->dkd;
        adaptive->return_delta[GRAY_ROUTE_LWL] = args->lwl;
        adaptive->return_delta[GRAY_ROUTE_DWD] = args->dwd;
        adaptive->return_delta[GRAY_ROUTE_LKL] = args->lkl;
    }
    if (!error && matched)
        error = fast_display_set_gray_adaptive(adaptive);
    return error;
}
static void report_calibration(const calibration_args_t *args, const gray_adaptive_t *adaptive,
                               bool matched) {
    char line[160];
    snprintf(line, sizeof line,
             "\r\nCAL_BEGIN BD=%u BL=%u WD=%u WL=%u DL=%u LD=%u HOLD=%u SPAN=%u VCOM_CHOICE=%u\r\n",
             args->bd, args->bl, args->wd, args->wl, args->dl, args->ld, args->holds, args->span,
             calibration_vcom);
    say(line);
    if (matched) {
        snprintf(line, sizeof line, "\r\nMATCH_DELTAS DKD=%d LWL=%d DWD=%d LKL=%d\r\n",
                 adaptive->return_delta[GRAY_ROUTE_DKD], adaptive->return_delta[GRAY_ROUTE_LWL],
                 adaptive->return_delta[GRAY_ROUTE_DWD], adaptive->return_delta[GRAY_ROUTE_LKL]);
        say(line);
    }
}
