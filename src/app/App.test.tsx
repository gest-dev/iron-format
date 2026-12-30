import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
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
  it("mostra a transcrição em Vídeo com os modelos e o aviso de download", async () => {
    render(<App />);
    const nav = (await screen.findAllByRole("navigation"))[0]!;
    await userEvent.click(within(nav).getByRole("button", { name: /^(Vídeo|Video)$/ }));
    await userEvent.click(await screen.findByRole("radio", { name: /Transcrever para texto|Transcribe to text/ }));
    const model = await screen.findByLabelText(/Modelo de voz|Speech model/);
    expect(model).toHaveValue("small");
    expect(within(model).getAllByRole("option")).toHaveLength(4);
    expect(screen.getByText(/baixado uma única vez|downloaded once/)).toBeInTheDocument();
  });
});
