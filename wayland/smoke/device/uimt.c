// Test helper: a virtual multi-touch screen through /dev/uinput (type B protocol). Usage:
//   uimt <fingers> <cx> <cy> <sep0> <dsep> <dx> <dy> <steps>   (pixels)
// <fingers> touch points in a horizontal row centred on (cx,cy), <sep0> apart; each of the <steps> steps (16 ms apart) moves the row by (dx,dy)
// and widens the spacing by <dsep> (a pinch). The fingers lift at the end.
#include <fcntl.h>
#include <linux/uinput.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>
static int fd;
static void ev(int t, int c, int v) { struct input_event e = {0}; e.type = t; e.code = c; e.value = v; write(fd, &e, sizeof e); }
static void absinfo(int code, int max) {
    struct uinput_abs_setup a = {.code = code, .absinfo = {.maximum = max}};
    ioctl(fd, UI_ABS_SETUP, &a);
}
int main(int argc, char **argv) {
    if (argc < 9) { fprintf(stderr, "usage: uimt fingers cx cy sep0 dsep dx dy steps\n"); return 2; }
    int n = atoi(argv[1]), cx = atoi(argv[2]), cy = atoi(argv[3]), sep0 = atoi(argv[4]), dsep = atoi(argv[5]), dx = atoi(argv[6]), dy = atoi(argv[7]), steps = atoi(argv[8]);
    fd = open("/dev/uinput", O_WRONLY);
    if (fd < 0) { perror("uinput"); return 1; }
    ioctl(fd, UI_SET_EVBIT, EV_KEY); ioctl(fd, UI_SET_KEYBIT, BTN_TOUCH);
    ioctl(fd, UI_SET_EVBIT, EV_ABS);
    ioctl(fd, UI_SET_ABSBIT, ABS_MT_SLOT); ioctl(fd, UI_SET_ABSBIT, ABS_MT_TRACKING_ID);
    ioctl(fd, UI_SET_ABSBIT, ABS_MT_POSITION_X); ioctl(fd, UI_SET_ABSBIT, ABS_MT_POSITION_Y);
    ioctl(fd, UI_SET_PROPBIT, INPUT_PROP_DIRECT);
    struct uinput_setup s = {.id = {BUS_USB, 0x1234, 0x567a, 1}};
    strcpy(s.name, "twl-test-touch");
    ioctl(fd, UI_DEV_SETUP, &s);
    absinfo(ABS_MT_SLOT, 9); absinfo(ABS_MT_TRACKING_ID, 65535);
    absinfo(ABS_MT_POSITION_X, 1279); absinfo(ABS_MT_POSITION_Y, 2771);
    ioctl(fd, UI_DEV_CREATE);
    usleep(1500000);
    for (int st = 0; st <= steps; st++) {
        int sep = sep0 + dsep * st;
        for (int i = 0; i < n; i++) {
            ev(EV_ABS, ABS_MT_SLOT, i);
            if (st == 0) ev(EV_ABS, ABS_MT_TRACKING_ID, 100 + i);
            ev(EV_ABS, ABS_MT_POSITION_X, cx + dx * st + (2 * i - (n - 1)) * sep / 2);
            ev(EV_ABS, ABS_MT_POSITION_Y, cy + dy * st);
        }
        if (st == 0) ev(EV_KEY, BTN_TOUCH, 1);
        ev(EV_SYN, SYN_REPORT, 0);
        usleep(16000);
    }
    for (int i = 0; i < n; i++) { ev(EV_ABS, ABS_MT_SLOT, i); ev(EV_ABS, ABS_MT_TRACKING_ID, -1); }
    ev(EV_KEY, BTN_TOUCH, 0);
    ev(EV_SYN, SYN_REPORT, 0);
    usleep(300000);
    ioctl(fd, UI_DEV_DESTROY);
    return 0;
}
