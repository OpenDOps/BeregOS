import {
  Callout,
  Card,
  CardBody,
  CardHeader,
  Grid,
  H1,
  H2,
  H3,
  Stack,
  Table,
  Text,
  useCanvasState,
  useHostTheme,
} from "cursor/canvas";

type Kind = "servo" | "held" | "power" | "free";

type HeaderPin = {
  key: string;
  label: string;
  pad: string;
  kind: Kind;
  detail: string;
  body: string;
};

const J2: HeaderPin[] = [
  {
    key: "J2-1",
    label: "3V3",
    pad: "3V3",
    kind: "power",
    detail: "Power",
    body: "3.3 V supply. Not a GPIO.",
  },
  {
    key: "J2-2",
    label: "EN",
    pad: "EN",
    kind: "power",
    detail: "Reset",
    body: "CHIP_PU. The EN button resets the module. Not a GPIO the pin service leases.",
  },
  {
    key: "J2-3",
    label: "VP",
    pad: "GPIO36",
    kind: "held",
    detail: "Input only",
    body: "GPIO36 is input only, so it cannot drive a servo frame. Reserved in the descriptor.",
  },
  {
    key: "J2-4",
    label: "VN",
    pad: "GPIO39",
    kind: "held",
    detail: "Input only",
    body: "GPIO39 is input only. Reserved in the descriptor.",
  },
  {
    key: "J2-5",
    label: "IO34",
    pad: "GPIO34",
    kind: "held",
    detail: "Input only",
    body: "GPIO34 is input only. Reserved in the descriptor.",
  },
  {
    key: "J2-6",
    label: "IO35",
    pad: "GPIO35",
    kind: "held",
    detail: "Input only",
    body: "GPIO35 is input only. Reserved in the descriptor.",
  },
  {
    key: "J2-7",
    label: "IO32",
    pad: "GPIO32",
    kind: "servo",
    detail: "Zoom · ledc3",
    body: "Lens zoom. Catalog id ledc3, LEDC timer 3, high speed, channel 3. Period 20 ms. Idle low. Header J2 pin 7. Bindings are lens only. The image receives ledc3.",
  },
  {
    key: "J2-8",
    label: "IO33",
    pad: "GPIO33",
    kind: "free",
    detail: "Not in the catalog",
    body: "GPIO33 can drive PWM. It is not in this descriptor, so the pin service does not lease it.",
  },
  {
    key: "J2-9",
    label: "IO25",
    pad: "GPIO25",
    kind: "servo",
    detail: "Yaw · ledc0",
    body: "Gimbal yaw. Catalog id ledc0, LEDC timer 0, high speed, channel 0. Periods 20 ms and 5 ms. Idle low. Header J2 pin 9. This timer is yaw's alone. ADC2 on this pad is unused.",
  },
  {
    key: "J2-10",
    label: "IO26",
    pad: "GPIO26",
    kind: "servo",
    detail: "Pitch · ledc1",
    body: "Gimbal pitch. Catalog id ledc1, LEDC timer 1, high speed, channel 1. Period 20 ms. Idle low. Header J2 pin 10.",
  },
  {
    key: "J2-11",
    label: "IO27",
    pad: "GPIO27",
    kind: "servo",
    detail: "Roll · ledc2",
    body: "Gimbal roll. Catalog id ledc2, LEDC timer 2, high speed, channel 2. Period 20 ms. Idle low. Header J2 pin 11.",
  },
  {
    key: "J2-12",
    label: "IO14",
    pad: "GPIO14",
    kind: "held",
    detail: "Boot pulse",
    body: "GPIO14 is MTMS and pulses at boot. A servo on it would twitch. Reserved in the descriptor.",
  },
  {
    key: "J2-13",
    label: "IO12",
    pad: "GPIO12",
    kind: "held",
    detail: "Strap, MTDI",
    body: "GPIO12 is a strapping pin and selects the flash voltage. Reserved in the descriptor.",
  },
  {
    key: "J2-14",
    label: "GND",
    pad: "GND",
    kind: "power",
    detail: "Ground",
    body: "Ground. Not a GPIO.",
  },
  {
    key: "J2-15",
    label: "IO13",
    pad: "GPIO13",
    kind: "free",
    detail: "Not in the catalog",
    body: "GPIO13 can drive PWM. It is not in this descriptor.",
  },
  {
    key: "J2-16",
    label: "D2",
    pad: "GPIO9",
    kind: "held",
    detail: "Flash",
    body: "GPIO9 is a flash data line inside the module. Reserved. Using it drops the program.",
  },
  {
    key: "J2-17",
    label: "D3",
    pad: "GPIO10",
    kind: "held",
    detail: "Flash",
    body: "GPIO10 is a flash data line. Reserved.",
  },
  {
    key: "J2-18",
    label: "CMD",
    pad: "GPIO11",
    kind: "held",
    detail: "Flash",
    body: "GPIO11 is the flash command line. Reserved.",
  },
  {
    key: "J2-19",
    label: "5V",
    pad: "5V",
    kind: "power",
    detail: "Power",
    body: "5 V from USB. Not a GPIO. Power the board from one source only.",
  },
];

const J3: HeaderPin[] = [
  {
    key: "J3-1",
    label: "GND",
    pad: "GND",
    kind: "power",
    detail: "Ground",
    body: "Ground. Not a GPIO.",
  },
  {
    key: "J3-2",
    label: "IO23",
    pad: "GPIO23",
    kind: "free",
    detail: "Not in the catalog",
    body: "GPIO23 can drive PWM. It is not in this descriptor.",
  },
  {
    key: "J3-3",
    label: "IO22",
    pad: "GPIO22",
    kind: "free",
    detail: "Not in the catalog",
    body: "GPIO22 can drive PWM. It is not in this descriptor.",
  },
  {
    key: "J3-4",
    label: "TX",
    pad: "GPIO1",
    kind: "held",
    detail: "UART0 TX",
    body: "GPIO1 is UART0 TX, wired to the USB-serial bridge. It is the kernel console. Reserved.",
  },
  {
    key: "J3-5",
    label: "RX",
    pad: "GPIO3",
    kind: "held",
    detail: "UART0 RX",
    body: "GPIO3 is UART0 RX, the other half of the console. Reserved.",
  },
  {
    key: "J3-6",
    label: "IO21",
    pad: "GPIO21",
    kind: "free",
    detail: "Not in the catalog",
    body: "GPIO21 can drive PWM. It is not in this descriptor.",
  },
  {
    key: "J3-7",
    label: "GND",
    pad: "GND",
    kind: "power",
    detail: "Ground",
    body: "Ground. Not a GPIO.",
  },
  {
    key: "J3-8",
    label: "IO19",
    pad: "GPIO19",
    kind: "free",
    detail: "Not in the catalog",
    body: "GPIO19 can drive PWM. It is not in this descriptor.",
  },
  {
    key: "J3-9",
    label: "IO18",
    pad: "GPIO18",
    kind: "free",
    detail: "Not in the catalog",
    body: "GPIO18 can drive PWM. It is not in this descriptor.",
  },
  {
    key: "J3-10",
    label: "IO5",
    pad: "GPIO5",
    kind: "held",
    detail: "Strap",
    body: "GPIO5 is a strapping pin. Reserved, so the servo catalog does not take it.",
  },
  {
    key: "J3-11",
    label: "IO17",
    pad: "GPIO17",
    kind: "free",
    detail: "Not in the catalog",
    body: "GPIO17 can drive PWM. It is not in this descriptor.",
  },
  {
    key: "J3-12",
    label: "IO16",
    pad: "GPIO16",
    kind: "free",
    detail: "Not in the catalog",
    body: "GPIO16 can drive PWM. It is not in this descriptor.",
  },
  {
    key: "J3-13",
    label: "IO4",
    pad: "GPIO4",
    kind: "free",
    detail: "Not in the catalog",
    body: "GPIO4 can drive PWM. It is not in this descriptor.",
  },
  {
    key: "J3-14",
    label: "IO0",
    pad: "GPIO0",
    kind: "held",
    detail: "BOOT button",
    body: "GPIO0 is the BOOT strap. Low at reset enters download mode. Reserved.",
  },
  {
    key: "J3-15",
    label: "IO2",
    pad: "GPIO2",
    kind: "held",
    detail: "Strap",
    body: "GPIO2 must be low or floating to enter download mode. Reserved.",
  },
  {
    key: "J3-16",
    label: "IO15",
    pad: "GPIO15",
    kind: "held",
    detail: "Strap, MTDO",
    body: "GPIO15 is a strapping pin. Reserved.",
  },
  {
    key: "J3-17",
    label: "D1",
    pad: "GPIO8",
    kind: "held",
    detail: "Flash",
    body: "GPIO8 is a flash data line. Reserved.",
  },
  {
    key: "J3-18",
    label: "D0",
    pad: "GPIO7",
    kind: "held",
    detail: "Flash",
    body: "GPIO7 is a flash data line. Reserved.",
  },
  {
    key: "J3-19",
    label: "CLK",
    pad: "GPIO6",
    kind: "held",
    detail: "Flash clock",
    body: "GPIO6 is the flash clock. Reserved.",
  },
];

const ALL = [...J2, ...J3];

function fillFor(kind: Kind, theme: ReturnType<typeof useHostTheme>): string {
  if (kind === "servo") return theme.accent.primary;
  if (kind === "held") return theme.fill.secondary;
  if (kind === "power") return theme.fill.tertiary;
  return theme.bg.elevated;
}

function PinButton({
  pin,
  active,
  onSelect,
}: {
  pin: HeaderPin;
  active: boolean;
  onSelect: () => void;
}) {
  const theme = useHostTheme();
  const servo = pin.kind === "servo";
  return (
    <button
      type="button"
      onClick={onSelect}
      style={{
        display: "flex",
        flexDirection: "column",
        alignItems: "flex-start",
        gap: 1,
        width: "100%",
        textAlign: "left",
        padding: "4px 8px",
        borderRadius: 4,
        border: `1px solid ${
          active
            ? servo
              ? theme.text.onAccent
              : theme.accent.primary
            : theme.stroke.tertiary
        }`,
        background: fillFor(pin.kind, theme),
        color: servo ? theme.text.onAccent : theme.text.primary,
        cursor: "pointer",
        font: "inherit",
      }}
    >
      <span style={{ fontWeight: 600, fontSize: 12 }}>
        {pin.label} · {pin.pad}
      </span>
      <span style={{ fontSize: 11, opacity: 0.85 }}>{pin.detail}</span>
    </button>
  );
}

function Legend() {
  const theme = useHostTheme();
  const items: Array<{ kind: Kind; label: string }> = [
    { kind: "servo", label: "Leased servo" },
    { kind: "held", label: "Reserved" },
    { kind: "power", label: "Power" },
    { kind: "free", label: "On the header, not leased" },
  ];
  return (
    <Stack gap={6}>
      {items.map((item) => (
        <span
          key={item.label}
          style={{
            display: "inline-flex",
            alignItems: "center",
            gap: 8,
            color: theme.text.secondary,
            fontSize: 12,
          }}
        >
          <span
            style={{
              width: 10,
              height: 10,
              background: fillFor(item.kind, theme),
              border: `1px solid ${theme.stroke.secondary}`,
            }}
          />
          {item.label}
        </span>
      ))}
    </Stack>
  );
}

function Column({
  title,
  pins,
  selectedKey,
  onSelect,
}: {
  title: string;
  pins: HeaderPin[];
  selectedKey: string;
  onSelect: (key: string) => void;
}) {
  return (
    <Stack gap={6}>
      <H3>{title}</H3>
      <Stack gap={3}>
        {pins.map((pin) => (
          <PinButton
            key={pin.key}
            pin={pin}
            active={pin.key === selectedKey}
            onSelect={() => onSelect(pin.key)}
          />
        ))}
      </Stack>
    </Stack>
  );
}

export default function Esp32DevkitcPins() {
  const [selectedKey, setSelectedKey] = useCanvasState("pin", "J2-9");
  const selected = ALL.find((pin) => pin.key === selectedKey);

  return (
    <Stack gap={20}>
      <Stack gap={6}>
        <H1>ESP32-DevKitC pins</H1>
        <Text tone="secondary">
          ESP32-WROOM-32E on DevKitC V4. USB is at the bottom of this drawing,
          the antenna at the top. Gimbal takes yaw, pitch, and roll. Lens
          takes zoom. Idle is low. The driver receives the catalog id.
        </Text>
      </Stack>

      <Grid columns="minmax(0, 1.5fr) minmax(220px, 0.8fr)" gap={20}>
        <Stack gap={12}>
          <Text size="small" tone="tertiary">
            J2 is the left header and J3 is the right, pin 1 at the antenna.
          </Text>
          <Grid columns={2} gap={12}>
            <Column
              title="J2"
              pins={J2}
              selectedKey={selectedKey}
              onSelect={setSelectedKey}
            />
            <Column
              title="J3"
              pins={J3}
              selectedKey={selectedKey}
              onSelect={setSelectedKey}
            />
          </Grid>
          <Legend />
        </Stack>
        <Stack gap={12}>
          {selected ? (
            <Card>
              <CardHeader>
                {selected.label} · {selected.pad}
              </CardHeader>
              <CardBody>
                <Stack gap={8}>
                  <Text weight="semibold">{selected.detail}</Text>
                  <Text>{selected.body}</Text>
                </Stack>
              </CardBody>
            </Card>
          ) : null}
          <Callout tone="info">
            Each leased pin has its own LEDC timer, so a 5 ms yaw leaves
            pitch, roll, and zoom at 20 ms. GPIO14 is reserved because it
            pulses at boot.
          </Callout>
        </Stack>
      </Grid>

      <Stack gap={8}>
        <H2>Catalog the driver can lease</H2>
        <Table
          headers={["Role", "Catalog id", "Pad", "Header", "Timer", "Periods"]}
          rows={[
            ["Yaw", "ledc0", "GPIO25", "J2-9", "LEDC timer 0", "20 ms, 5 ms"],
            ["Pitch", "ledc1", "GPIO26", "J2-10", "LEDC timer 1", "20 ms"],
            ["Roll", "ledc2", "GPIO27", "J2-11", "LEDC timer 2", "20 ms"],
            ["Zoom", "ledc3", "GPIO32", "J2-7", "LEDC timer 3", "20 ms"],
          ]}
          striped
        />
        <Text size="small" tone="tertiary">
          Grant pool 64 KB, cap 8 KB. Flash is 4 MB and erases at 4 KB, so
          each image keeps its own half. The ESP-IDF bootloader owns the
          kernel pair. The radio stays off until the device experiments.
        </Text>
      </Stack>

      <Stack gap={8}>
        <H2>Reserved pads</H2>
        <Table
          headers={["Pads", "Why they stay out of the lease"]}
          rows={[
            ["GPIO6–GPIO11", "SPI flash inside the module"],
            ["GPIO1, GPIO3", "UART0, the USB console"],
            ["GPIO0, GPIO2, GPIO5, GPIO12, GPIO15", "Strapping pins"],
            ["GPIO14", "MTMS pulses at boot"],
            ["GPIO34, GPIO35, GPIO36, GPIO39", "Input only"],
          ]}
          striped
        />
      </Stack>

      <Text size="small" tone="tertiary">
        Source: Espressif ESP32-DevKitC V4 user guide, headers J2 and J3.
        Descriptor: docs/step5/esp32.board.toml.
      </Text>
    </Stack>
  );
}
