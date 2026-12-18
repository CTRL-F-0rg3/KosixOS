#ifndef KOSIX_DEV_USB_H
#define KOSIX_DEV_USB_H

#include <stddef.h>
#include <stdint.h>

#define USB_INFO_IFACES 8

enum usb_driver { USB_DRIVER_NONE, USB_DRIVER_HUB, USB_DRIVER_HID, USB_DRIVER_STORAGE, USB_DRIVER_NET, USB_DRIVER_BLUETOOTH };

/* One attached device, as SYS_USB_LIST reports it. */
struct usb_info {
  uint16_t vendor;
  uint16_t product;
  uint8_t dev_class;
  uint8_t subclass;
  uint8_t protocol;
  uint8_t speed;
  uint8_t port;
  uint8_t depth;
  uint8_t driver;
  uint8_t iface_count;
  uint8_t ifaces[USB_INFO_IFACES][3]; /* class, subclass, protocol */
};

void usb_init(void);
void usb_poll(void);
size_t usb_list(struct usb_info *out, size_t max);

#endif
