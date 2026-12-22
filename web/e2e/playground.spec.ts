import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";

const status = (page: Page) => page.getByRole("status");

test.beforeEach(async ({ page }) => {
  await page.goto("/");
  // The example is loaded only after the wasm module has initialised.
  await expect(status(page)).toHaveText(/^Paused before line \d+, after 0 instructions\.$/);
});

test("runs the example to the end and rewinds", async ({ page }) => {
  await page.getByRole("button", { name: "Run" }).click();
  await expect(status(page)).toHaveText(/^Finished, after \d+ instructions\.$/);
  await expect(page.locator("#output")).toContainText("past the fence: 40.77");
  await expect(page.getByRole("button", { name: "Step line" })).toBeDisabled();

  await page.getByRole("button", { name: "Rewind" }).click();
  await expect(status(page)).toHaveText(/after 0 instructions\.$/);
  await expect(page.locator("#output")).toHaveText("");
});

test("steps into the function and back out by line", async ({ page }) => {
  const stepLine = page.getByRole("button", { name: "Step line" });
  // Three statements run before the call: g, v, then the call itself.
  for (let i = 0; i < 4; i += 1) await stepLine.click();
  await expect(page.locator("#frames > li").first()).toContainText("range at instruction");
  await expect(page.locator(".line--current")).toHaveCount(1);
  await expect(page.locator(".line--current")).toContainText("return speed");

  await page.getByRole("button", { name: "Back line" }).click();
  await expect(page.locator("#frames > li")).toHaveCount(1);
});

test("underlines a unit error after typing stops", async ({ page }) => {
  await page.getByRole("textbox", { name: "Program source" }).fill("let x = 1[m] + 2[s];\n");
  await expect(status(page)).toHaveText("The program has 1 problem.");
  await expect(page.locator("#highlight mark")).toHaveCount(1);
  await expect(page.getByRole("button", { name: "Run" })).toBeDisabled();
});

test("works from the keyboard", async ({ page }) => {
  await page.getByRole("button", { name: "Step line" }).focus();
  await page.keyboard.press("Enter");
  await expect(status(page)).not.toHaveText(/after 0 instructions\.$/);
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Shift+Tab");
  await expect(page.getByRole("button", { name: "Back instr." })).toBeFocused();
});

test("has no WCAG 2.2 AA violations", async ({ page }) => {
  await page.getByRole("button", { name: "Step line" }).click();
  const results = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
    .analyze();
  expect(results.violations).toEqual([]);
});

// A long message scrolls, and a scroll box has to be reachable from the keyboard.
test("has no WCAG 2.2 AA violations while showing an error", async ({ page }) => {
  await page.getByLabel("Program source").fill("let a = 3[m] + 2[s];");
  await expect(page.getByRole("region", { name: "Problems" })).toContainText("cannot add [m] and [s]");
  const results = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
    .analyze();
  expect(results.violations).toEqual([]);
});

// Writes the README image; run with UPDATE_SCREENSHOT=1 after a visual change.
test("captures the README screenshot", async ({ page }) => {
  test.skip(!process.env.UPDATE_SCREENSHOT, "set UPDATE_SCREENSHOT=1 to rewrite the image");
  await page.setViewportSize({ width: 1280, height: 860 });
  const stepLine = page.getByRole("button", { name: "Step line" });
  for (let i = 0; i < 4; i += 1) await stepLine.click();
  await page.getByRole("button", { name: "Step instr." }).click();
  await page.screenshot({ path: "../docs/images/playground.png", fullPage: true });
});
