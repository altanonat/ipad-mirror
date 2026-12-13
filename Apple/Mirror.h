#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>

typedef struct Receiver Receiver;
typedef struct {
    float x, y, pressure, tiltX, tiltY;
    uint8_t phase; // 1 down, 2 drag, 3 up
    uint8_t mouse;
} PencilSample;
Receiver *mirror_create(void);
void mirror_pencil(Receiver *, PencilSample);
int32_t mirror_run(Receiver *, uint32_t code, bool usb, void (*display)(const Receiver *, const uint8_t *, size_t));
void mirror_stop(Receiver *);
void mirror_destroy(Receiver *);

#ifdef MIRROR_DESKTOP
typedef struct Sender Sender;
Sender *mirror_connect(void (*input)(PencilSample));
void mirror_close(Sender *);
bool mirror_send(Sender *, const uint8_t *, size_t);
#endif
