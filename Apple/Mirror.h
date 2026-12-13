#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>

typedef struct Receiver Receiver;
Receiver *mirror_create(void);
int32_t mirror_run(Receiver *, uint32_t code, bool usb, void (*display)(const Receiver *, const uint8_t *, size_t));
void mirror_stop(Receiver *);
void mirror_destroy(Receiver *);

#ifdef MIRROR_DESKTOP
typedef struct Sender Sender;
Sender *mirror_connect(void);
bool mirror_send(Sender *, const uint8_t *, size_t);
#endif
