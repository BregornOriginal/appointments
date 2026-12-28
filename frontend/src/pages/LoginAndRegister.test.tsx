import "@testing-library/jest-dom/vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppRoutes } from "../App";

describe("Login and Registration flows (RTL)", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("renders login form with explicit account_type selector (BR-003)", async () => {
    vi.spyOn(globalThis, "fetch").mockResolvedValue(
      new Response(JSON.stringify({ error: { code: "unauthorized", message: "Auth required" } }), {
        status: 401,
        headers: { "Content-Type": "application/json" }
      })
    );

    render(
      <MemoryRouter initialEntries={["/ingresar"]}>
        <AppRoutes />
      </MemoryRouter>
    );

    expect(screen.getByRole("heading", { name: "Iniciar sesión" })).toBeInTheDocument();
    const select = screen.getByLabelText("Tipo de cuenta") as HTMLSelectElement;
    expect(select.value).toBe("patient");
    fireEvent.change(select, { target: { value: "clinic_staff" } });
    expect(select.value).toBe("clinic_staff");
  });

  it("loads current legal documents on the registration page and toggles patient DOB requirement", async () => {
    vi.spyOn(globalThis, "fetch").mockImplementation((input) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.includes("/legal_documents/current")) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              data: [
                {
                  id: 1,
                  document_type: "terms_of_service",
                  version: "1.0",
                  locale: "es-AR",
                  title: "Términos y Condiciones",
                  content: "Contenido sintético de términos.",
                  content_digest: "a".repeat(64),
                  published_at: "2026-12-01T00:00:00Z",
                  effective_at: "2026-12-01T00:00:00Z"
                }
              ]
            }),
            { status: 200, headers: { "Content-Type": "application/json" } }
          )
        );
      }

      return Promise.resolve(
        new Response(JSON.stringify({ error: { code: "unauthorized", message: "Auth required" } }), {
          status: 401,
          headers: { "Content-Type": "application/json" }
        })
      );
    });

    render(
      <MemoryRouter initialEntries={["/registro"]}>
        <AppRoutes />
      </MemoryRouter>
    );

    await waitFor(() => {
      expect(screen.getByText(/Términos y Condiciones/i)).toBeInTheDocument();
    });
    expect(screen.getByLabelText(/Fecha de nacimiento/i)).toBeInTheDocument();

    fireEvent.change(screen.getByLabelText("Tipo de cuenta"), { target: { value: "clinic_staff" } });
    expect(screen.queryByLabelText(/Fecha de nacimiento/i)).not.toBeInTheDocument();
  });
});
