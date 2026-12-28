import { expect, test } from "@playwright/test";

test.describe("Integrated Full-Stack Journeys (Phases 1–3)", () => {
  test("public user discovers published clinic, inspects catalog, and checks available slots without internal time-off reasons", async ({
    page
  }) => {
    await page.goto("/");

    await expect(page.getByRole("heading", { name: "Kineo Palermo" })).toBeVisible();
    await page.getByRole("link", { name: /Ver profesionales y servicios/i }).first().click();

    await expect(page).toHaveURL(/\/clinicas\/kineo-palermo/);
    await expect(page.getByRole("heading", { name: "Kineo Palermo" })).toBeVisible();
    await expect(page.getByText("Kinesiología Traumatológica").first()).toBeVisible();
    await expect(page.getByRole("heading", { name: "Julieta Ramos" })).toBeVisible();

    // Phase 4: select next Monday so seeded schedules guarantee available slots
    const now = new Date();
    const daysUntilMonday = ((1 - now.getDay() + 7) % 7) || 7;
    const nextMonday = new Date(now.getTime() + daysUntilMonday * 24 * 60 * 60 * 1000);
    const mondayIso = `${nextMonday.getFullYear()}-${String(nextMonday.getMonth() + 1).padStart(2, "0")}-${String(nextMonday.getDate()).padStart(2, "0")}`;

    await page.getByLabel("Fecha").fill(mondayIso);
    await expect(page.getByText(/09:00\s*–\s*09:45/)).toBeVisible();
    // Internal time-off reasons must never leak on public pages
    await expect(page.getByText("Ateneo clínico interno")).not.toBeVisible();
  });

  test("patient logs in via HttpOnly cookie session, views portal & active sessions, and logs out", async ({
    page
  }) => {
    await page.goto("/ingresar?tipo=patient");
    await page.getByLabel("Correo electrónico").fill("paciente@appointments.test");
    await page.getByLabel("Contraseña").fill("PatientPass!2026");
    await page.getByRole("button", { name: "Ingresar" }).click();

    await expect(page).toHaveURL(/\/paciente/);
    await expect(page.getByRole("heading", { name: "Portal de Pacientes" })).toBeVisible();

    // Verify no auth tokens leaked into localStorage/sessionStorage (ADR-0008 / SEC-001)
    const storageLen = await page.evaluate(() => window.localStorage.length + window.sessionStorage.length);
    expect(storageLen).toBe(0);

    await page.getByRole("link", { name: "Mi Cuenta y Sesiones" }).click();
    await expect(page).toHaveURL(/\/cuenta/);
    await expect(page.getByText("Sesión actual")).toBeVisible();

    await page.getByRole("button", { name: "Cerrar sesión" }).click();
    await expect(page).toHaveURL(/\/$/);
  });

  test("institutional owner manages organization, clinic, professionals and services", async ({ page }) => {
    await page.goto("/ingresar?tipo=clinic_staff");
    await page.getByLabel("Correo electrónico").fill("titular@appointments.test");
    await page.getByLabel("Contraseña").fill("StaffPass!2026");
    await page.getByRole("button", { name: "Ingresar" }).click();

    await expect(page).toHaveURL(/\/institucional/);
    await expect(page.getByRole("heading", { name: "Portal Institucional" })).toBeVisible();

    // Verify organization switcher between pending and approved organizations
    const orgSelect = page.getByLabel("Organización activa:");
    await expect(orgSelect).toBeVisible();
    const kineoOption = await orgSelect.locator("option", { hasText: "Kineo Palermo" }).getAttribute("value");
    if (kineoOption) {
      await orgSelect.selectOption(kineoOption);
    }

    await page.getByRole("button", { name: "Clínica (Fase 2)" }).click();
    await expect(page.getByLabel("Nombre de la clínica")).toHaveValue("Kineo Palermo");
    await expect(page.getByLabel(/Horizonte de disponibilidad pública/i)).toHaveValue("30");

    await page.getByRole("button", { name: "Profesionales y Servicios (Fase 3)" }).click();
    await expect(page.getByText("Julieta Ramos")).toBeVisible();
    await expect(page.getByText("Rehabilitación Deportiva").first()).toBeVisible();

    await page.getByRole("button", { name: "Agenda y Calendario (Fase 4)" }).click();
    await expect(page.getByRole("heading", { name: "Calendario centralizado de la clínica" })).toBeVisible();
    await expect(page.getByText("09:00 – 13:00").first()).toBeVisible();
  });

  test("platform admin views pending organizations, minimized user directory, and audit log", async ({ page }) => {
    await page.goto("/ingresar?tipo=platform_staff");
    await page.getByLabel("Correo electrónico").fill("admin@appointments.test");
    await page.getByLabel("Contraseña").fill("AdminPass!2026");
    await page.getByRole("button", { name: "Ingresar" }).click();

    await expect(page).toHaveURL(/\/admin/);
    await expect(page.getByRole("heading", { name: "Portal Administrativo" })).toBeVisible();
    await expect(page.getByText(/Rehab Sur \(Pendiente\)/)).toBeVisible();

    await page.getByRole("button", { name: /Usuarios/ }).click();
    await expect(page.getByText("paciente@appointments.test")).toBeVisible();
    // Minimized PII check: patient DNI must not appear in admin table
    await expect(page.getByText("36123456")).not.toBeVisible();

    await page.getByRole("button", { name: /Auditoría/ }).click();
    await expect(page.getByText("auth.login").first()).toBeVisible();
  });
});
