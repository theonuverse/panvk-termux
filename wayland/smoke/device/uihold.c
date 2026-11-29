// Adapted from the old termux-wayland test helper: like uikey, but holds the keys for argv[2] ms (key repeat tests). Build with the NDK, run with adb shell (it opens /dev/uinput).
// Test helper: a virtual USB-style keyboard through /dev/uinput (adb shell has access). Usage: uikey 125+15 | uikey 125+32  (evdev codes joined by +)
#include <fcntl.h>
#include <sys/ioctl.h>
#include <linux/uinput.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
static int fd;
static void ev(int t, int c, int v) { struct input_event e = {0}; e.type = t; e.code = c; e.value = v; write(fd, &e, sizeof e); }
int main(int argc, char **argv) {
    fd = open("/dev/uinput", O_WRONLY);
    if (fd < 0) { perror("uinput"); return 1; }
    ioctl(fd, UI_SET_EVBIT, EV_KEY);
    for (int k = 1; k < 255; k++) ioctl(fd, UI_SET_KEYBIT, k);
    struct uinput_setup s = {.id = {BUS_USB, 0x1234, 0x5678, 1}};
    strcpy(s.name, "twl-test-keyboard");
    ioctl(fd, UI_DEV_SETUP, &s);
    ioctl(fd, UI_DEV_CREATE);
    usleep(1500000);
    int keys[8], n = 0;
    for (char *p = strtok(argv[1], "+"); p; p = strtok(0, "+")) keys[n++] = atoi(p);
    for (int i = 0; i < n; i++) { ev(EV_KEY, keys[i], 1); ev(EV_SYN, 0, 0); usleep(30000); }
    usleep(argc > 2 ? atoi(argv[2]) * 1000 : 0); /* hold */
    for (int i = n - 1; i >= 0; i--) { ev(EV_KEY, keys[i], 0); ev(EV_SYN, 0, 0); usleep(30000); }
    usleep(300000);
    ioctl(fd, UI_DEV_DESTROY);
    return 0;
}
