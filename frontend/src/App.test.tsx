import { describe, expect, it } from "vitest";
import { render, screen } from "@testing-library/react";
import "@testing-library/jest-dom/vitest";
import { App } from "./App";

describe("App (Phase 1.0 Foundation)", () => {
  it("renders the Argentine Spanish landing shell with the three platform portals", () => {
    render(<App />);

    expect(
      screen.getByRole("heading", {
        name: /Plataforma de Turnos de Kinesiología y Rehabilitación/i
      })
    ).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Portal de Pacientes" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Portal Institucional" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Portal Administrativo" })).toBeInTheDocument();
  });
});
