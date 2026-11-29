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

type Kind = "servo" | "mic" | "held" | "power" | "ground" | "free";

type HeaderPin = {
  key: string;
  label: string;
  pad: string;
  kind: Kind;
  detail: string;
  body: string;
};

type Known = { kind: Kind; detail: string; body: string };

const BY_PAD: Record<string, Known> = {
  PE9: {
    kind: "servo",
    detail: "Yaw · tim1.ch1",
    body: "Gimbal yaw. TIM1 channel 1, alternate function 1. Periods 20 ms and 5 ms. Idle low. This pad is also D71.",
  },
  PD15: {
    kind: "servo",
    detail: "Pitch · tim4.ch4",
    body: "Gimbal pitch. TIM4 channel 4. Period 20 ms. Idle low. Shares TIM4 with roll.",
  },
  PD14: {
    kind: "servo",
    detail: "Roll · tim4.ch3",
    body: "Gimbal roll. TIM4 channel 3. Period 20 ms. Idle low. Shares TIM4 with pitch.",
  },
  PA6: {
    kind: "servo",
    detail: "Zoom · tim3.ch1",
    body: "Lens zoom. TIM3 channel 1. Period 20 ms. Idle low. Bindings are lens only.",
  },
  PE5: {
    kind: "mic",
    detail: "Mic clock · SAI1_CK2",
    body: "Clock for all ten PDM microphones. SAI1_CK2, alternate function 2. Header D58.",
  },
  PE6: {
    kind: "mic",
    detail: "Mics 1–2 · SAI1_D1",
    body: "SAI1_D1. Two PDM mics share this data pin. Default solder bridge puts PE6 on D59.",
  },
  PE4: {
    kind: "mic",
    detail: "Mics 3–4 · SAI1_D2",
    body: "SAI1_D2. Header D57.",
  },
  PF10: {
    kind: "mic",
    detail: "Mics 5–6 · SAI1_D3",
    body: "SAI1_D3 on A5. Open SB60 so this pad is not the analog path.",
  },
  PD6: {
    kind: "mic",
    detail: "Mics 7–8 · SAI4_D1",
    body: "SAI4_D1. Header D52. The silkscreen says USART2 RX.",
  },
  PC7: {
    kind: "mic",
    detail: "Mics 9–10 · DFSDM",
    body: "DFSDM1_DATIN3. Header D21. The last pair, because the other SAI PDM data pins are Ethernet.",
  },
  PB0: {
    kind: "free",
    detail: "LD1, still GPIO",
    body: "Green user LED while SB39 is fitted. Also D33. The pad stays a GPIO.",
  },
  PE1: {
    kind: "free",
    detail: "LD2, still GPIO",
    body: "Yellow user LED. The pad stays a GPIO.",
  },
  PB14: {
    kind: "free",
    detail: "LD3, still GPIO",
    body: "Red user LED. The pad stays a GPIO.",
  },
  PC13: {
    kind: "free",
    detail: "B1, still GPIO",
    body: "User button. The pad stays a GPIO.",
  },
  PA11: {
    kind: "free",
    detail: "USB D−, still GPIO",
    body: "USB D− while SB21 is fitted. Open SB21 and this pad is a free GPIO.",
  },
  PA12: {
    kind: "free",
    detail: "USB D+, still GPIO",
    body: "USB D+ while SB22 is fitted. Open SB22 and this pad is a free GPIO.",
  },
  PD8: {
    kind: "held",
    detail: "Reserved. USART3 TX",
    body: "Reserved. ST-LINK virtual COM port, USART3 TX. Morpho CN12 pin 10.",
  },
  PD9: {
    kind: "held",
    detail: "Reserved. USART3 RX",
    body: "Reserved. ST-LINK virtual COM port, USART3 RX. Morpho CN11 pin 69.",
  },
  PA1: {
    kind: "held",
    detail: "Reserved. RMII clock",
    body: "Reserved. Ethernet RMII reference clock to the LAN8742. Morpho CN11 pin 30.",
  },
  PA2: {
    kind: "held",
    detail: "Reserved. RMII MDIO",
    body: "Reserved. Ethernet RMII MDIO. Morpho CN12 pin 35.",
  },
  PC1: {
    kind: "held",
    detail: "Reserved. RMII MDC",
    body: "Reserved. Ethernet RMII MDC. Morpho CN11 pin 36.",
  },
  PA7: {
    kind: "held",
    detail: "Reserved. RMII CRS_DV",
    body: "Reserved. Ethernet RMII carrier sense. Morpho CN12 pin 15. D11 is PB5 unless the solder bridges are moved.",
  },
  PC4: {
    kind: "held",
    detail: "Reserved. RMII RXD0",
    body: "Reserved. Ethernet RMII RXD0. Morpho CN12 pin 34.",
  },
  PC5: {
    kind: "held",
    detail: "Reserved. RMII RXD1",
    body: "Reserved. Ethernet RMII RXD1. Morpho CN12 pin 6.",
  },
  PG11: {
    kind: "held",
    detail: "Reserved. RMII TX enable",
    body: "Reserved. Ethernet RMII TX enable. Morpho CN11 pin 70.",
  },
  PG13: {
    kind: "held",
    detail: "Reserved. RMII TXD0",
    body: "Reserved. Ethernet RMII TXD0. Morpho CN11 pin 68.",
  },
  PB13: {
    kind: "held",
    detail: "Reserved. RMII TXD1",
    body: "Reserved. Ethernet RMII TXD1 while JP6 is fitted. Header D18.",
  },
  PA13: {
    kind: "free",
    detail: "SWDIO",
    body: "Shared with the ST-LINK debug port. Leave it as SWD.",
  },
  PA14: {
    kind: "free",
    detail: "SWCLK",
    body: "Shared with the ST-LINK debug port. Leave it as SWD.",
  },
  GND: { kind: "ground", detail: "Ground", body: "Ground." },
  AGND: { kind: "ground", detail: "Analog ground", body: "Analog ground." },
  "3V3": { kind: "power", detail: "Power, 3.3 V", body: "3.3 V." },
  "3V3_VDD": { kind: "power", detail: "Power, 3.3 V", body: "3.3 V MCU supply on the Morpho header." },
  "5V": { kind: "power", detail: "Power, 5 V", body: "5 V." },
  "5V_EXT": { kind: "power", detail: "Power, 5 V", body: "External 5 V on the Morpho header." },
  "5V_USB_STLK": {
    kind: "power",
    detail: "Power, ST-LINK 5 V",
    body: "5 V from the ST-LINK USB connector.",
  },
  VIN: { kind: "power", detail: "Power, VIN", body: "External VIN." },
  IOREF: { kind: "power", detail: "Power, IOREF", body: "IO reference, 3.3 V on this board." },
  AVDD: { kind: "power", detail: "Power, VDDA", body: "Analog supply." },
  VREFP: { kind: "power", detail: "Power, VREF+", body: "ADC reference." },
  VBAT: { kind: "power", detail: "Power, VBAT", body: "Backup battery pin." },
  NRST: { kind: "free", detail: "Reset", body: "NRST." },
  NC: { kind: "free", detail: "No connect", body: "This hole is not connected." },
  BOOT0: {
    kind: "free",
    detail: "Boot strap",
    body: "BOOT0. A jumper on CN11 pins 5 and 7 can pull it high.",
  },
};

function known(pad: string): Known {
  return (
    BY_PAD[pad] ?? {
      kind: "free" as const,
      detail: "On the header",
      body: `${pad} is on the header. It is not a servo, a microphone, or a reserved pad.`,
    }
  );
}

type Cell = [number, string, string] | [number, string, string, Known];

function cells(conn: string, row: Cell[]): HeaderPin[] {
  return row.map((cell) => {
    const [n, silk, pad] = cell;
    const info = cell.length === 4 ? cell[3] : known(pad);
    return {
      key: `${conn}-${n}`,
      label: `${n} ${silk}`,
      pad,
      kind: info.kind,
      detail: info.detail,
      body: info.body,
    };
  });
}

const CN10_LEFT = cells("CN10", [
  [1, "AVDD", "AVDD"],
  [3, "AGND", "AGND"],
  [5, "GND", "GND"],
  [7, "A6", "PF4"],
  [9, "A7", "PF5"],
  [11, "A8", "PF6"],
  [13, "D26", "PG6"],
  [15, "D27", "PB2"],
  [17, "GND", "GND"],
  [19, "D28", "PD13"],
  [21, "D29", "PD12"],
  [23, "D30", "PD11"],
  [25, "D31", "PE2"],
  [27, "GND", "GND"],
  [29, "D32", "PA0"],
  [31, "D33", "PB0"],
  [33, "D34", "PE0"],
]);

const CN10_RIGHT = cells("CN10", [
  [2, "D7", "PG12"],
  [4, "D6", "PE9"],
  [6, "D5", "PE11"],
  [8, "D4", "PE14"],
  [10, "D3", "PE13"],
  [12, "D2", "PG14"],
  [14, "D1", "PB6"],
  [16, "D0", "PB7"],
  [18, "D42", "PE8"],
  [20, "D41", "PE7"],
  [22, "GND", "GND"],
  [24, "D40", "PE10"],
  [26, "D39", "PE12"],
  [
    28,
    "D38",
    "PE6",
    {
      kind: "free",
      detail: "PE6 only if SB73 is on",
      body: "Same pad as D59. The default bridge puts PE6 on D59, the microphone pair. This hole is TIM1_BKIN2 when that bridge is moved.",
    },
  ],
  [30, "D37", "PE15"],
  [32, "D36", "PB10"],
  [34, "D35", "PB11"],
]);

const CN7_LEFT = cells("CN7", [
  [1, "D16", "PC6"],
  [3, "D17", "PB15"],
  [5, "D18", "PB13"],
  [7, "D19", "PB12"],
  [9, "D20", "PA15"],
  [11, "D21", "PC7"],
  [13, "D22", "PB5"],
  [15, "D23", "PB3"],
  [17, "D24", "PA4"],
  [19, "D25", "PB4"],
]);

const CN7_RIGHT = cells("CN7", [
  [2, "D15", "PB8"],
  [4, "D14", "PB9"],
  [6, "VREFP", "VREFP"],
  [8, "GND", "GND"],
  [10, "D13", "PA5"],
  [12, "D12", "PA6"],
  [14, "D11", "PB5"],
  [16, "D10", "PD14"],
  [18, "D9", "PD15"],
  [20, "D8", "PF3"],
]);

const CN8_LEFT = cells("CN8", [
  [1, "NC", "NC"],
  [3, "IOREF", "IOREF"],
  [5, "NRST", "NRST"],
  [7, "3V3", "3V3"],
  [9, "5V", "5V"],
  [11, "GND", "GND"],
  [13, "GND", "GND"],
  [15, "VIN", "VIN"],
]);

const CN8_RIGHT = cells("CN8", [
  [2, "D43", "PC8"],
  [4, "D44", "PC9"],
  [6, "D45", "PC10"],
  [8, "D46", "PC11"],
  [10, "D47", "PC12"],
  [12, "D48", "PD2"],
  [14, "D49", "PG2"],
  [16, "D50", "PG3"],
]);

const CN9_LEFT = cells("CN9", [
  [1, "A0", "PA3"],
  [3, "A1", "PC0"],
  [5, "A2", "PC3"],
  [7, "A3", "PB1"],
  [9, "A4", "PC2"],
  [11, "A5", "PF10"],
  [13, "D72", "PB2"],
  [15, "D71", "PE9"],
  [17, "D70", "PF2"],
  [19, "D69", "PF1"],
  [21, "D68", "PF0"],
  [23, "GND", "GND"],
  [25, "D67", "PD0"],
  [27, "D66", "PD1"],
  [29, "D65", "PG0"],
]);

const CN9_RIGHT = cells("CN9", [
  [2, "D51", "PD7"],
  [4, "D52", "PD6"],
  [6, "D53", "PD5"],
  [8, "D54", "PD4"],
  [10, "D55", "PD3"],
  [12, "GND", "GND"],
  [14, "D56", "PE2"],
  [16, "D57", "PE4"],
  [18, "D58", "PE5"],
  [20, "D59", "PE6"],
  [22, "D60", "PE3"],
  [24, "D61", "PF8"],
  [26, "D62", "PF7"],
  [28, "D63", "PF9"],
  [30, "D64", "PG1"],
]);

const CN11: Array<[number, string, number, string]> = [
  [1, "PC10", 2, "PC11"],
  [3, "PC12", 4, "PD2"],
  [5, "3V3_VDD", 6, "5V_EXT"],
  [7, "BOOT0", 8, "GND"],
  [9, "PF6", 10, "NC"],
  [11, "PF7", 12, "IOREF"],
  [13, "PA13", 14, "NRST"],
  [15, "PA14", 16, "3V3"],
  [17, "PA15", 18, "5V"],
  [19, "GND", 20, "GND"],
  [21, "PB7", 22, "GND"],
  [23, "PC13", 24, "VIN"],
  [25, "PC14", 26, "NC"],
  [27, "PC15", 28, "PA0"],
  [29, "PH0", 30, "PA1"],
  [31, "PH1", 32, "PA4"],
  [33, "VBAT", 34, "PB0"],
  [35, "PC2", 36, "PC1"],
  [37, "PC3", 38, "PC0"],
  [39, "PD4", 40, "PD3"],
  [41, "PD5", 42, "PG2"],
  [43, "PD6", 44, "PG3"],
  [45, "PD7", 46, "PE2"],
  [47, "PE3", 48, "PE4"],
  [49, "GND", 50, "PE5"],
  [51, "PF1", 52, "PF2"],
  [53, "PF0", 54, "PF8"],
  [55, "PD1", 56, "PF9"],
  [57, "PD0", 58, "PG1"],
  [59, "PG0", 60, "GND"],
  [61, "PE1", 62, "PE6"],
  [63, "PG9", 64, "PG15"],
  [65, "PG12", 66, "PG10"],
  [67, "NC", 68, "PG13"],
  [69, "PD9", 70, "PG11"],
];

const CN12: Array<[number, string, number, string]> = [
  [1, "PC9", 2, "PC8"],
  [3, "PB8", 4, "PC6"],
  [5, "PB9", 6, "PC5"],
  [7, "VREFP", 8, "5V_USB_STLK"],
  [9, "GND", 10, "PD8"],
  [11, "PA5", 12, "PA12"],
  [13, "PA6", 14, "PA11"],
  [15, "PA7", 16, "PB12"],
  [17, "PB6", 18, "PB11"],
  [19, "PC7", 20, "GND"],
  [21, "PA9", 22, "PB2"],
  [23, "PA8", 24, "PB1"],
  [25, "PB10", 26, "PB15"],
  [27, "PB4", 28, "PB14"],
  [29, "PB5", 30, "PB13"],
  [31, "PB3", 32, "AGND"],
  [33, "PA10", 34, "PC4"],
  [35, "PA2", 36, "PF5"],
  [37, "PA3", 38, "PF4"],
  [39, "GND", 40, "PE8"],
  [41, "PD13", 42, "PF10"],
  [43, "PD12", 44, "PE7"],
  [45, "PD11", 46, "PD14"],
  [47, "PE10", 48, "PD15"],
  [49, "PE12", 50, "PF14"],
  [51, "PE14", 52, "PE9"],
  [53, "PE15", 54, "GND"],
  [55, "PE13", 56, "PE11"],
  [57, "PF13", 58, "PF3"],
  [59, "PF12", 60, "PF15"],
  [61, "PG14", 62, "PF11"],
  [63, "GND", 64, "PE0"],
  [65, "PD10", 66, "PG8"],
  [67, "PG7", 68, "PG5"],
  [69, "PG4", 70, "PG6"],
];

function morpho(conn: string, pairs: Array<[number, string, number, string]>): [HeaderPin[], HeaderPin[]] {
  const left: HeaderPin[] = [];
  const right: HeaderPin[] = [];
  for (const [ln, lpad, rn, rpad] of pairs) {
    const li = known(lpad);
    const ri = known(rpad);
    left.push({
      key: `${conn}-${ln}`,
      label: `${ln} ${lpad}`,
      pad: lpad,
      kind: li.kind,
      detail: li.detail,
      body: li.body,
    });
    right.push({
      key: `${conn}-${rn}`,
      label: `${rn} ${rpad}`,
      pad: rpad,
      kind: ri.kind,
      detail: ri.detail,
      body: ri.body,
    });
  }
  return [left, right];
}

const [CN11_ODD, CN11_EVEN] = morpho("CN11", CN11);
const [CN12_ODD, CN12_EVEN] = morpho("CN12", CN12);

const ALL: HeaderPin[] = [
  ...CN10_LEFT,
  ...CN10_RIGHT,
  ...CN7_LEFT,
  ...CN7_RIGHT,
  ...CN8_LEFT,
  ...CN8_RIGHT,
  ...CN9_LEFT,
  ...CN9_RIGHT,
  ...CN11_ODD,
  ...CN11_EVEN,
  ...CN12_ODD,
  ...CN12_EVEN,
];

function fillFor(kind: Kind, theme: ReturnType<typeof useHostTheme>): string {
  if (kind === "servo") return theme.accent.primary;
  if (kind === "mic") return theme.accent.control;
  if (kind === "held") return theme.fill.secondary;
  if (kind === "power") return theme.fill.tertiary;
  if (kind === "ground") return theme.bg.editor;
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
  const marked = pin.kind === "servo" || pin.kind === "mic";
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
        padding: "3px 6px",
        borderRadius: 4,
        border: `1px solid ${
          active
            ? marked
              ? theme.text.onAccent
              : theme.accent.primary
            : theme.stroke.tertiary
        }`,
        background: fillFor(pin.kind, theme),
        color: marked ? theme.text.onAccent : theme.text.primary,
        cursor: "pointer",
        font: "inherit",
      }}
    >
      <span style={{ fontWeight: 600, fontSize: 11 }}>
        {pin.label} · {pin.pad}
      </span>
      <span style={{ fontSize: 10, opacity: 0.85 }}>{pin.detail}</span>
    </button>
  );
}

function Legend() {
  const theme = useHostTheme();
  const items: Array<{ kind: Kind; label: string }> = [
    { kind: "servo", label: "Servo" },
    { kind: "mic", label: "Microphone" },
    { kind: "held", label: "Reserved" },
    { kind: "power", label: "Power" },
    { kind: "ground", label: "Ground" },
    { kind: "free", label: "Other header pin" },
  ];
  return (
    <Grid columns={3} gap={6}>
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
    </Grid>
  );
}

function Pair({
  title,
  caption,
  left,
  right,
  selectedKey,
  onSelect,
}: {
  title: string;
  caption: string;
  left: HeaderPin[];
  right: HeaderPin[];
  selectedKey: string;
  onSelect: (key: string) => void;
}) {
  const rows = Math.max(left.length, right.length);
  return (
    <Stack gap={6}>
      <Stack gap={2}>
        <H3>{title}</H3>
        <Text size="small" tone="tertiary">
          {caption}
        </Text>
      </Stack>
      <Stack gap={3}>
        {Array.from({ length: rows }, (_, index) => (
          <Grid key={index} columns={2} gap={4}>
            {left[index] ? (
              <PinButton
                pin={left[index]}
                active={left[index].key === selectedKey}
                onSelect={() => onSelect(left[index].key)}
              />
            ) : (
              <span />
            )}
            {right[index] ? (
              <PinButton
                pin={right[index]}
                active={right[index].key === selectedKey}
                onSelect={() => onSelect(right[index].key)}
              />
            ) : (
              <span />
            )}
          </Grid>
        ))}
      </Stack>
    </Stack>
  );
}

export default function NucleoH723zgPins() {
  const [selectedKey, setSelectedKey] = useCanvasState("pin", "CN10-4");
  const selected = ALL.find((pin) => pin.key === selectedKey);

  return (
    <Stack gap={20}>
      <Stack gap={6}>
        <H1>NUCLEO-H723ZG pin map</H1>
        <Text tone="secondary">
          STM32H723ZGT6 on the Nucleo-144. Every Zio and Morpho hole is on
          this map, including power, ground, and the reserved pads. A
          reserved pad says Reserved on the pin. Pin 1 of each connector is
          at the ST-LINK end. The left column is the odd pin number.
        </Text>
      </Stack>

      <Grid columns="minmax(0, 1fr) minmax(220px, 280px)" gap={16}>
        <Legend />
        {selected ? (
          <Card>
            <CardHeader>
              {selected.label} · {selected.pad}
            </CardHeader>
            <CardBody>
              <Stack gap={6}>
                <Text weight="semibold">{selected.detail}</Text>
                <Text size="small">{selected.body}</Text>
              </Stack>
            </CardBody>
          </Card>
        ) : null}
      </Grid>

      <H2>Zio headers</H2>
      <Text size="small" tone="tertiary">
        CN10 and CN7 are the left pair. CN8 and CN9 are the right pair. CN8
        is the Arduino power header.
      </Text>
      <Grid columns={2} gap={16}>
        <Pair
          title="CN10"
          caption="Left, ST-LINK end."
          left={CN10_LEFT}
          right={CN10_RIGHT}
          selectedKey={selectedKey}
          onSelect={setSelectedKey}
        />
        <Pair
          title="CN8"
          caption="Right, ST-LINK end. Power and ground."
          left={CN8_LEFT}
          right={CN8_RIGHT}
          selectedKey={selectedKey}
          onSelect={setSelectedKey}
        />
        <Pair
          title="CN7"
          caption="Left, below CN10. D18 is reserved Ethernet."
          left={CN7_LEFT}
          right={CN7_RIGHT}
          selectedKey={selectedKey}
          onSelect={setSelectedKey}
        />
        <Pair
          title="CN9"
          caption="Right, below CN8. Microphone clock and four data pairs."
          left={CN9_LEFT}
          right={CN9_RIGHT}
          selectedKey={selectedKey}
          onSelect={setSelectedKey}
        />
      </Grid>

      <H2>Morpho headers</H2>
      <Text size="small" tone="tertiary">
        CN11 is the left outer header. CN12 is the right outer header. The
        console and the rest of the Ethernet pins are here. The same MCU pad
        can also appear on a Zio hole.
      </Text>
      <Grid columns={2} gap={16}>
        <Pair
          title="CN11"
          caption="Odd pins on the left, even pins on the right."
          left={CN11_ODD}
          right={CN11_EVEN}
          selectedKey={selectedKey}
          onSelect={setSelectedKey}
        />
        <Pair
          title="CN12"
          caption="USART3 TX is pin 10. RMII RXD1 is pin 6."
          left={CN12_ODD}
          right={CN12_EVEN}
          selectedKey={selectedKey}
          onSelect={setSelectedKey}
        />
      </Grid>

      <Callout tone="info">
        Reserved means the descriptor keeps the lease off that pad. The
        console is USART3 on PD8 and PD9. Ethernet is the LAN8742 RMII set.
        Power and ground stay on the map as power and ground.
      </Callout>

      <Stack gap={8}>
        <H2>Servos</H2>
        <Table
          headers={["Role", "Catalog id", "Pad", "Header", "Timer", "Periods"]}
          rows={[
            ["Yaw", "tim1.ch1", "PE9", "D6", "TIM1", "20 ms, 5 ms"],
            ["Pitch", "tim4.ch4", "PD15", "D9", "TIM4", "20 ms"],
            ["Roll", "tim4.ch3", "PD14", "D10", "TIM4", "20 ms"],
            ["Zoom", "tim3.ch1", "PA6", "D12", "TIM3", "20 ms"],
          ]}
          striped
        />
      </Stack>

      <Stack gap={8}>
        <H2>Ten PDM microphones</H2>
        <Table
          headers={["Mics", "Pad", "Header", "Function"]}
          rows={[
            ["Clock, all ten", "PE5", "D58", "SAI1_CK2"],
            ["1 and 2", "PE6", "D59", "SAI1_D1"],
            ["3 and 4", "PE4", "D57", "SAI1_D2"],
            ["5 and 6", "PF10", "A5", "SAI1_D3"],
            ["7 and 8", "PD6", "D52", "SAI4_D1"],
            ["9 and 10", "PC7", "D21", "DFSDM1_DATIN3"],
          ]}
          striped
        />
      </Stack>

      <Text size="small" tone="tertiary">
        Source: UM2407 Rev 6, Zio tables 18–21 and Morpho table 22.
        Descriptor: docs/step5/stm32h723.board.toml.
      </Text>
    </Stack>
  );
}
