import "@testing-library/jest-dom/vitest";
import { render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppRoutes } from "./App";

describe("App SPA portals (es-AR)", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("renders the three portals and public clinic directory section in es-AR", async () => {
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
      return Promise.resolve(
        new Response(JSON.stringify({ data: [] }), {
          status: 200,
          headers: { "Content-Type": "application/json" }
        })
      );
    });

    render(
      <MemoryRouter initialEntries={["/"]}>
        <AppRoutes />
      </MemoryRouter>
    );

    expect(
      screen.getByRole("heading", {
        name: /Plataforma de Turnos de Kinesiología y Rehabilitación/i
      })
    ).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Portal de Pacientes" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Portal Institucional" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Portal Administrativo" })).toBeInTheDocument();
    expect(await screen.findByText(/No se encontraron clínicas publicadas/i)).toBeInTheDocument();
  });
});
