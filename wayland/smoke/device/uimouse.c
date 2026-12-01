// Test helper: a virtual relative mouse through /dev/uinput (adb shell has access). Usage: uimouse <dx> <dy> <count> [settle-ms]
// emits <count> relative moves of (dx, dy), 4 ms apart, so a pointer-capture test can move further than the screen is wide.
#include <fcntl.h>
#include <linux/uinput.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>
static int fd;
static void ev(int t, int c, int v) { struct input_event e = {0}; e.type = t; e.code = c; e.value = v; write(fd, &e, sizeof e); }
static void moves(int dx, int dy, int n) {
    for (int i = 0; i < n; i++) {
        if (dx) ev(EV_REL, REL_X, dx);
        if (dy) ev(EV_REL, REL_Y, dy);
        ev(EV_SYN, 0, 0);
        usleep(8000);
    }
}
int main(int argc, char **argv) {
    if (argc >= 8 && !strcmp(argv[1], "drag")) {
        // uimouse drag <px> <py> <pn> <dx> <dy> <dn>: move (px,py) pn times from the screen centre to the target, press the left button,
        // move (dx,dy) dn times (a drag), release. Like a real mouse: the button press and the motion with the button held reach the app.
        fd = open("/dev/uinput", O_WRONLY);
        if (fd < 0) { perror("uinput"); return 1; }
        ioctl(fd, UI_SET_EVBIT, EV_KEY); ioctl(fd, UI_SET_KEYBIT, BTN_LEFT); ioctl(fd, UI_SET_KEYBIT, BTN_RIGHT);
        ioctl(fd, UI_SET_EVBIT, EV_REL); ioctl(fd, UI_SET_RELBIT, REL_X); ioctl(fd, UI_SET_RELBIT, REL_Y); ioctl(fd, UI_SET_RELBIT, REL_WHEEL);
        struct uinput_setup s = {.id = {BUS_USB, 0x1234, 0x5679, 1}};
        strcpy(s.name, "twl-test-mouse");
        ioctl(fd, UI_DEV_SETUP, &s);
        ioctl(fd, UI_DEV_CREATE);
        usleep(1500000);
        // the pointer starts in the middle of the screen
        moves(atoi(argv[2]), atoi(argv[3]), atoi(argv[4]));
        usleep(400000);
        ev(EV_KEY, BTN_LEFT, 1); ev(EV_SYN, 0, 0);
        usleep(150000);
        moves(atoi(argv[5]), atoi(argv[6]), atoi(argv[7]));
        usleep(150000);
        ev(EV_KEY, BTN_LEFT, 0); ev(EV_SYN, 0, 0);
        usleep(500000);
        ioctl(fd, UI_DEV_DESTROY);
        return 0;
    }
    if (argc < 4) { fprintf(stderr, "usage: uimouse dx dy count [settle-ms]\n"); return 2; }
    fd = open("/dev/uinput", O_WRONLY);
    if (fd < 0) { perror("uinput"); return 1; }
    ioctl(fd, UI_SET_EVBIT, EV_KEY);
    ioctl(fd, UI_SET_KEYBIT, BTN_LEFT);
    ioctl(fd, UI_SET_KEYBIT, BTN_RIGHT);
    ioctl(fd, UI_SET_EVBIT, EV_REL);
    ioctl(fd, UI_SET_RELBIT, REL_X);
    ioctl(fd, UI_SET_RELBIT, REL_Y);
    ioctl(fd, UI_SET_RELBIT, REL_WHEEL);
    struct uinput_setup s = {.id = {BUS_USB, 0x1234, 0x5679, 1}};
    strcpy(s.name, "twl-test-mouse");
    ioctl(fd, UI_DEV_SETUP, &s);
    ioctl(fd, UI_DEV_CREATE);
    usleep(argc > 4 ? atoi(argv[4]) * 1000 : 1500000);
    int dx = atoi(argv[1]), dy = atoi(argv[2]), n = atoi(argv[3]);
    for (int i = 0; i < n; i++) {
        if (dx) ev(EV_REL, REL_X, dx);
        if (dy) ev(EV_REL, REL_Y, dy);
        ev(EV_SYN, 0, 0);
        usleep(4000);
    }
    usleep(300000);
    ioctl(fd, UI_DEV_DESTROY);
    return 0;
}
