import { render, screen } from "@testing-library/react";
import App from "./App";

// Fora do Tauri não há backend: a interface deve abrir e não exibir dados simulados.
describe("App fora do Tauri", () => {
  it("renderiza a navegação principal sem quebrar", async () => {
    render(<App />);
    const nav = await screen.findAllByRole("navigation");
    expect(nav.length).toBeGreaterThan(0);
    // A marca é "Iron" + "Format" em spans separados.
    expect(nav.some((n) => n.textContent?.includes("IronFormat"))).toBe(true);
  });
});
