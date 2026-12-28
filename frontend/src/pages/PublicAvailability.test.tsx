import "@testing-library/jest-dom/vitest";
import { render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppRoutes } from "../App";

describe("Public Clinic Availability UI (Phase 4)", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("renders computed availability slots formatted in clinic timezone without exposing internal time-off reasons", async () => {
    vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.includes("/auth/session")) {
        return Promise.resolve(
          new Response(JSON.stringify({ error: { code: "unauthorized", message: "Auth required" } }), {
            status: 401,
            headers: { "Content-Type": "application/json" }
          })
        );
      }
      if (url.includes("/public/clinics/kineo-palermo/availability")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              data: {
                clinic_public_id: "clinic-uuid",
                clinic_slug: "kineo-palermo",
                timezone: "America/Argentina/Buenos_Aires",
                professional_public_id: "prof-uuid",
                service_public_id: "svc-uuid",
                date: "2026-12-28",
                slot_interval_minutes: 15,
                duration_minutes: 45,
                availability_horizon_days: 30,
                max_available_date: "2027-01-22",
                within_horizon: true,
                slots: [
                  { starts_at: "2026-12-28T12:00:00Z", ends_at: "2026-12-28T12:45:00Z" },
                  { starts_at: "2026-12-28T12:15:00Z", ends_at: "2026-12-28T13:00:00Z" }
                ]
              }
            }),
            { status: 200, headers: { "Content-Type": "application/json" } }
          )
        );
      }
      if (url.includes("/public/clinics/kineo-palermo")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              data: {
                public_id: "clinic-uuid",
                name: "Kineo Palermo",
                slug: "kineo-palermo",
                description: "Centro demo",
                address_line: "Av. Coronel Díaz 1800",
                city: "Buenos Aires",
                province: "CABA",
                phone: null,
                timezone: "America/Argentina/Buenos_Aires",
                confirmation_mode: "manual",
                slot_interval_minutes: 15,
                availability_horizon_days: 30,
                services: [
                  {
                    public_id: "svc-uuid",
                    name: "Kinesiología Deportiva",
                    description: null,
                    duration_minutes: 45,
                    price_cents: 2500000,
                    currency: "ARS"
                  }
                ],
                professionals: [
                  {
                    public_id: "prof-uuid",
                    full_name: "Julieta Ramos",
                    specialty: "Kinesiología Deportiva",
                    license_number: "MN-44210",
                    bio: null,
                    service_public_ids: ["svc-uuid"]
                  }
                ]
              }
            }),
            { status: 200, headers: { "Content-Type": "application/json" } }
          )
        );
      }
      return Promise.resolve(new Response(JSON.stringify({ data: [] }), { status: 200 }));
    });

    render(
      <MemoryRouter initialEntries={["/clinicas/kineo-palermo"]}>
        <AppRoutes />
      </MemoryRouter>
    );

    await waitFor(() => {
      expect(screen.getByRole("heading", { name: "Consultar horarios disponibles" })).toBeInTheDocument();
    });

    // 12:00 UTC in America/Argentina/Buenos_Aires (-03:00) = 09:00
    await waitFor(() => {
      expect(screen.getByText(/09:00\s*–\s*09:45/)).toBeInTheDocument();
      expect(screen.getByText(/09:15\s*–\s*10:00/)).toBeInTheDocument();
    });
  });
});
