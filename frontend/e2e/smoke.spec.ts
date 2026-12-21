import { expect, test } from "@playwright/test";

test("renders the Phase 1.0 foundation landing page in es-AR", async ({ page }) => {
  await page.goto("/");
  await expect(
    page.getByRole("heading", {
      name: /Plataforma de Turnos de Kinesiología y Rehabilitación/i
    })
  ).toBeVisible();
  await expect(page.getByRole("heading", { name: "Portal de Pacientes" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Portal Institucional" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Portal Administrativo" })).toBeVisible();
});
