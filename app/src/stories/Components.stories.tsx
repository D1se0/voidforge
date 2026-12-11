import type { Meta, StoryObj } from "@storybook/react";
import { DiskHeatMap } from "../components/DiskHeatMap";
import { DeviceCard } from "../components/DeviceCard";
import { ConfirmGate } from "../components/ConfirmGate";
import { Badge, Meter, Stepper } from "../components/ui";
import { MOCK_DEVICES } from "../lib/mock";

const meta: Meta = { title: "VoidForge" };
export default meta;
type S = StoryObj;

export const HeatMapRunning: S = { render: () => <DiskHeatMap percent={42} pass={2} passes={3} bad={[10, 11, 200]} /> };
export const HeatMapIdle: S = { render: () => <DiskHeatMap percent={0} /> };
export const ProtectedDevice: S = { render: () => <DeviceCard d={MOCK_DEVICES[0]} onSelect={() => {}} /> };
export const FreeDevice: S = { render: () => <DeviceCard d={MOCK_DEVICES[1]} onSelect={() => {}} selected /> };
export const Confirmation: S = { render: () => <ConfirmGate device={MOCK_DEVICES[1]} delaySecs={5} mode="real" onConfirm={() => {}} onCancel={() => {}} /> };
export const Steps: S = { render: () => <Stepper steps={["Dispositivo", "Método", "Resumen", "Confirmar", "Ejecución"]} current={2} /> };
export const Meters: S = { render: () => <div className="space-y-3"><Meter value={64} label="p" /><Badge tone="ok">ok</Badge> <Badge tone="danger">danger</Badge> <Badge tone="ember">ember</Badge></div> };
