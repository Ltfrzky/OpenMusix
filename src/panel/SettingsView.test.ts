// @vitest-environment jsdom
import { afterEach, expect, test, vi } from "vitest";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { PRESETS } from "../lib/presets";
import type { Settings } from "../lib/types";
import SettingsView from "./SettingsView.svelte";

afterEach(cleanup);
const settings = {
  port: 7878, styles: { focus: PRESETS.spotlight, widget: PRESETS.glass },
  romanize: { enabled: false, display: "below" },
} as Settings;

test.each([80, 1024, 65535])("Apply accepts port %i", async (port) => {
  const onSave = vi.fn(async () => null);
  const { getByLabelText, getByText } = render(SettingsView, { settings, onSave });
  await fireEvent.input(getByLabelText("Local port"), { target: { value: String(port) } });
  await fireEvent.click(getByText("Apply"));
  expect(onSave).toHaveBeenCalledWith({ port });
});

test.each([0, 81, 1023, 70000])("Apply rejects port %i and names the exception", async (port) => {
  const onSave = vi.fn(async () => null);
  const { getByLabelText, getByText } = render(SettingsView, { settings, onSave });
  await fireEvent.input(getByLabelText("Local port"), { target: { value: String(port) } });
  await fireEvent.click(getByText("Apply"));
  expect(onSave).not.toHaveBeenCalled();
  expect(getByText("Choose port 80, or a port between 1024 and 65535.")).toBeTruthy();
});
