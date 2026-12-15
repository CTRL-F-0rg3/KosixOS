#ifndef KOSIX_DEV_PKTDEV_H
#define KOSIX_DEV_PKTDEV_H

/* Packet devices: kernel drivers that move whole packets (Ethernet frames
   from USB network adapters, HCI packets from Bluetooth adapters) for a
   userspace daemon (netd, btd) through SYS_PKT_LIST/SEND/RECV. */

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define PKT_MAX_DEVS 8
#define PKT_MAX_LEN 2048

enum pkt_kind { PKT_ETHERNET = 1, PKT_HCI = 2 };

#define PKT_F_PRESENT 1
#define PKT_F_LINK 2

/* HCI packet types (H4 indicators) */
#define PKT_HCI_COMMAND 1
#define PKT_HCI_ACL 2
#define PKT_HCI_EVENT 4

/* What SYS_PKT_LIST reports for one slot. */
struct pkt_info {
  uint8_t kind;
  uint8_t flags;
  uint16_t generation;
  uint8_t addr[6];
  uint16_t vendor;
  uint16_t product;
  uint16_t reserved;
  char driver[12];
  char model[40];
};

struct pkt_ops {
  /* Sends one packet; false when the device cannot take it now. */
  bool (*send)(void *ctx, uint8_t type, const uint8_t *data, uint32_t len);
};

int pkt_register(uint8_t kind, const char *driver, const char *model, uint16_t vendor, uint16_t product,
                 const struct pkt_ops *ops, void *ctx);
void pkt_set_addr(int dev, const uint8_t addr[6]);
void pkt_set_link(int dev, bool up);
/* Called by the driver for each received packet. */
void pkt_deliver(int dev, uint8_t type, const uint8_t *data, uint32_t len);
void pkt_unregister(int dev);

size_t pkt_list(struct pkt_info *out, size_t max);
/* Kernel buffers only; sys.c copies from and to userspace. */
int64_t pkt_send(uint64_t handle, uint8_t type, const uint8_t *data, uint32_t len);
int64_t pkt_recv(uint64_t handle, uint8_t *out, uint32_t cap);

#endif
