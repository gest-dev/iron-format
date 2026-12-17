# Instalar o IronFormat no Ubuntu

## Jeito mais simples (recomendado)

1. Baixe o arquivo do seu Ubuntu, por exemplo
   `ubuntu-26.04/amd64/ironformat_0.1.4_amd64.deb`.
2. Abra o **Terminal** na pasta do download e execute:

   ```bash
   sudo apt install ./ironformat_0.1.4_amd64.deb
   ```

   O APT instala o IronFormat **e todos os motores** (FFmpeg, ImageMagick,
   LibreOffice sem interface, Tesseract OCR, 7-Zip etc.). Não é preciso rodar
   mais nada.
3. Abra **IronFormat** no menu de aplicativos.

> Não use `dpkg -i` sozinho: ele não instala as dependências.

## Com o instalador auxiliar

Na pasta do release:

```bash
./install-ironformat.sh            # confere hash e arquitetura, mostra o resumo e pede confirmação
./install-ironformat.sh --dry-run  # só simula
```

## Pela interface gráfica

Em versões do Ubuntu cuja Central de Aplicativos aceita `.deb` local, clique
duas vezes no arquivo e em **Instalar**. Se isso não estiver disponível no seu
Ubuntu, use o comando acima.

## Requisitos

- Ubuntu Desktop 26.04 LTS amd64 (validado). Outras versões: veja `docs/STATUS.md`.
- Repositório **universe** ativado (padrão no Ubuntu Desktop).
- ~1,5 GB livres para o perfil completo (o LibreOffice é a maior parte).
- Internet durante a instalação, para o APT baixar os motores.

## Atualizar

Instale o `.deb` da nova versão da mesma forma. Fila, histórico, presets e
configurações são preservados.

## Remover

```bash
sudo apt remove ironformat
```

Seus arquivos convertidos e suas configurações em `~/.config/ironformat`,
`~/.local/share/ironformat` e `~/.cache/ironformat` são mantidos. Para apagar
também esses dados: `./uninstall-ironformat.sh --purge-user-data`.
Os motores (FFmpeg etc.) não são removidos porque outros programas podem
usá-los.
