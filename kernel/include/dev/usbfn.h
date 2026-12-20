#ifndef KOSIX_DEV_USBFN_H
#define KOSIX_DEV_USBFN_H

/* Function drivers on top of the xHCI driver (network adapters, Bluetooth).
   A driver claims a whole device in probe(), talks on ep0 with
   usbfn_control() and moves data asynchronously on up to USBFN_EPS bulk or
   interrupt endpoints: usbfn_submit() queues a transfer, complete() reports
   it from the USB thread. Everything runs under the big kernel lock. */

#include <stdbool.h>
#include <stdint.h>
#include "dev/usb.h"

#define USBFN_EPS 4
#define USBFN_QUEUE 16 /* transfers in flight per endpoint */
#define USBFN_CONFIGS 4 /* an iPhone keeps its Ethernet in the 3rd or 4th */

enum usbfn_type { USBFN_BULK = 2, USBFN_INTERRUPT = 3 };

struct usb_dev;

struct usbfn_ep {
  uint8_t addr; /* bEndpointAddress, bit 7 = IN */
  uint8_t type;
  uint16_t mps;
  uint8_t interval;
};

/* The configuration descriptors of a device, as read during enumeration. */
struct usbfn_configs {
  const uint8_t *desc[USBFN_CONFIGS];
  uint16_t len[USBFN_CONFIGS];
  unsigned count;
};

struct usbfn_driver {
  const char *name;
  uint8_t kind; /* enum usb_driver */
  /* Returns true when it takes the device. */
  bool (*probe)(struct usb_dev *d, const struct usb_info *info, const struct usbfn_configs *cfgs);
  /* A transfer from usbfn_submit() ended: status 0 or a negative completion
     code, len = bytes moved. */
  void (*complete)(void *ctx, unsigned ep, uint64_t tag, int status, uint32_t len);
  /* The device was unplugged; nothing reaches the driver after this. */
  void (*gone)(void *ctx);
};

extern const struct usbfn_driver usbnet_driver;
extern const struct usbfn_driver btusb_driver;

/* Control transfer on ep0; data goes through a bounce buffer. Returns the
   bytes moved or a negative error. */
int usbfn_control(struct usb_dev *d, uint8_t type, uint8_t request, uint16_t value, uint16_t index, void *data,
                  uint16_t len);
bool usbfn_set_config(struct usb_dev *d, uint8_t value);
/* Reads string descriptor `index` as ASCII; returns its length or -1. */
int usbfn_string(struct usb_dev *d, uint8_t index, char *out, unsigned cap);
/* Configures the endpoints and routes their completions to drv/ctx. */
bool usbfn_bind(struct usb_dev *d, const struct usbfn_driver *drv, void *ctx, const struct usbfn_ep *eps,
                unsigned count);
/* Queues one transfer; the buffer must not cross a 64 KiB boundary. */
bool usbfn_submit(struct usb_dev *d, unsigned ep, uint64_t phys, uint32_t len, uint64_t tag);
uint16_t usbfn_mps(struct usb_dev *d, unsigned ep);

void *usbfn_alloc(uint64_t *phys, unsigned pages);
void usbfn_free(uint64_t phys, unsigned pages);

/* Walks a configuration descriptor. */
struct usbfn_iface {
  uint8_t number, alt, cls, subclass, protocol;
  struct usbfn_ep eps[3];
  unsigned ep_count;
  const uint8_t *extra; /* class-specific descriptors after the interface one */
  uint16_t extra_len;
};
/* Fills up to `max` interfaces (every alternate setting); returns how many. */
unsigned usbfn_interfaces(const uint8_t *cfg, uint16_t total, struct usbfn_iface *out, unsigned max);

#endif
