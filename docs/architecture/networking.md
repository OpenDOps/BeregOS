# Networking

The kernel has one network stack on every board and every chip. The stack is written in this tree. It takes the ideas of [lwIP](https://savannah.nongnu.org/projects/lwip/) and does not link it: IPv4 and IPv6, ARP and neighbor discovery, UDP as one datagram, TCP as a byte stream beside UDP, and DHCP, SLAAC, or a static address. HTTP/1.0, HTTP/1.1, and HTTP/2 run on the TCP connection the service owns. HTTP/3 is QUIC on UDP, and the service owns that connection too. The same source is compiled into each kernel image. A board does not bring its own stack. The ESP32 image does not link ESP-IDF's lwIP either.

The closed code is the Espressif Wi-Fi and Bluetooth drivers, and those link only into an ESP32 image that uses them. The performance and security gates are step 7 of the [implementation plan](../implementation-plan.md). They land before the stack is written. A received frame is one pool packet. The install programs the slot from the receive buffer. A short frame, a length above 1500, and a bad checksum are dropped.

A peripheral driver moves frames between the wire and the stack. Drivers of one chip architecture are one source, shared by every board of that architecture, and rebuilt for that architecture. `board.toml` selects the driver, the pins, and the PHY. The stack does not name a register. A driver does not parse IP.

The net service owns the stack. It lives in `bereg-services`. An app never holds a UDP port or a TCP connection. The service copies payload bytes into a local socket, and the app receives on that socket. Two apps do not share a port or a connection. This is step 7 of the [implementation plan](../implementation-plan.md). The Mac gates use the fake driver. The Ethernet MAC and the Wi-Fi driver are the device sessions after the solid version.

```mermaid
flowchart BT
  app[local datagram or stream]
  service[net service on the executor]
  stack[IPv4, IPv6, UDP, TCP, HTTP, QUIC]
  driver[peripheral driver for this architecture]
  wire[PHY, jack, or radio]

  app --> service
  service --> stack
  stack --> driver
  driver --> wire
```

## The stack

The stack is IPv4 and IPv6, ARP and neighbor discovery, UDP, TCP, and address configuration. PPP and SLIP stay out. lwIP is the reference for the IP stack, not the code that runs. HTTP and QUIC are written here on top of it.

UDP is one datagram. TCP sits on IP beside UDP. It is a byte stream. On IPv4, DHCP obtains an address, or the stack uses a static address. On IPv6, SLAAC obtains an address, or the stack uses a static address. The choice and the address are keys in the [data partition](storage.md). The stack reads them. An image does not.

HTTP/1.0 and HTTP/1.1 are request and response bytes on the TCP connection the service owns. HTTP/1.0 closes that connection after one response. HTTP/1.1 may keep it and carry a second response. HTTP/2 is many streams on one TCP connection. One stream is one local stream. The service owns HPACK. The app receives the body. HTTP/3 is the same streams on QUIC. QUIC runs on UDP. The app does not receive the UDP datagram and does not hold the QUIC connection. A response body is the local stream `"net.http"`.

The service polls the stack from the kernel executor. A driver interrupt checks one packet out of the pool, enqueues that pointer, and returns. The queue does not hold a second copy. A full queue drops the frame and counts it. The interrupt does not call the stack and does not call an app. `checkout` of `len` bytes leaves the tail past `len` untouched. A frame the driver marks checked is not checksummed again.

A local datagram carries a UDP payload. The service writes the peer address beside that payload. A local stream carries a TCP payload. The stream cap is the one in [sockets](sockets.md). The packet pool holds the 1500-byte frames.

The management client uses this path once the link is up. It opens TLS on a TCP connection the stack owns, with the device key, and publishes the inventory. The camera's pitch, yaw, and zoom arrive as a UDP payload. The service writes a local datagram, and the camera app sends `motion.command` from that. In the step 6 test a datagram stands in for the network.

The host port feeds this same stack from a fake driver. A test injects one frame. Wi-Fi association is not part of the ESP32 QEMU step. That step runs local sockets only, with the radio drivers idle.

## Drivers

| Driver | Linked into | Source |
|---|---|---|
| STM32 Ethernet MAC | Cortex-M images whose board has that MAC | Open. One source for every such board. Rebuilt for Cortex-M. |
| ESP32 internal Ethernet MAC | ESP32 images whose board has the EMAC and a PHY | Open. The original ESP32 has this MAC. A jack is an external PHY on the board. Rebuilt for the ESP32. |
| External PHY, over MDIO | Any image whose board names that PHY chip | One source, rebuilt into each architecture that uses it. |
| SPI Ethernet | Images whose board names that chip | One source, rebuilt per architecture. This is the jack on a chip with no internal MAC. |
| Espressif Wi-Fi | ESP32 image, when the board uses Wi-Fi | Closed `libnet80211`, `libpp`, and `libphy`, plus the glue that delivers Ethernet frames into the stack. |
| Espressif Bluetooth | ESP32 image, when the board uses Bluetooth | Closed controller. Not an interface of this stack. |

An Ethernet frame does not enter the Wi-Fi driver. A Wi-Fi board does not link the Ethernet MAC. An Ethernet-only ESP32 image does not link the Wi-Fi or Bluetooth libraries.

Bluetooth is a second path beside the stack. The controller pushes bytes. The service copies them into a local socket. Those bytes do not enter the IP stack. The management client does not use this path.

On the ESP32 the Wi-Fi and Bluetooth drivers run on the protocol core. The stack runs on the application core, inside the net service. `Host` is not sent to the protocol core. That core does not run apps and does not enter an installable driver.

The original ESP32 is one chip. The radio is a block on that die, and the two documented cores run the drivers. There is no separate radio processor. The public manual covers the cores and the Ethernet MAC. It does not cover the radio registers those closed libraries program.

## The ESP32 drivers in the image

The closed drivers are libraries linked into the kernel image. Both cores boot that one image. There is no radio image to flash on its own. Mask ROM on the chip holds further radio code, and a flash write does not change the ROM.

A newer Wi-Fi or Bluetooth driver arrives as a new kernel image, built against a newer ESP-IDF blob set. The glue and the blobs are version-locked. The kernel A/B slot is that upgrade. The stack in this tree stays the one source.

The two cores share RAM. The linker script and the heap map keep allocation out of the Bluetooth window and out of the buffers the Wi-Fi driver takes when it starts. The grant pool is what remains after that start. A store into a driver buffer is not a fault. The mark is the linker and the heap, not a hardware wall.

Every received payload is untrusted on every board. The closed driver is kernel code this tree does not compile, in the same address space as the stack. An audit of this stack does not cover that driver. Replacing it is not part of this OS. The H723 Ethernet driver is source in this tree, so the audited path on that board is the driver plus this stack.

## Related

- [A network connection is not a local socket](../sockets.md#kinds)
- [ESP32 port](../architecture.md#boot-and-the-ports)
- [What the device reports](../app-lifecycle.md#what-the-device-reports)
- [Gimbal and zoom](../app-design-example.md)
- [Step 7. Networking](../implementation-plan.md#step-7-networking)
- [ESP32 kernel on QEMU](../implementation-plan.md#step-12-esp32-kernel-on-qemu)
- [Services](services.md)
- [Storage](storage.md)
- [Kernel pipe](proposals/kernel-pipe.md)
