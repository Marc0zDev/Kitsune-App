# Kitsune

Wallpaper em vídeo e estilo da barra de tarefas para Windows 11, em Rust.

| Pacote | O que faz |
| --- | --- |
| `core-win32` | Camada atrás dos ícones (`find_workerw`), barra de tarefas, detecção de tela cheia, `config.json` e aviso UI → daemon |
| `wallpaper-daemon` | Roda em segundo plano com ícone na bandeja; toca o vídeo com Media Foundation + Direct3D 11 |
| `config-ui` | Janela em egui: salva o `config.json`, avisa (ou inicia) o daemon e fecha |

## Usar

Compile com `cargo build --release` e abra `target\release\config-ui.exe`. Os dois `.exe`
precisam ficar na mesma pasta; `config.json` e `daemon.log` são criados ao lado deles.
Para pausar ou sair, use o ícone na bandeja.

Requisitos: Rust `stable-x86_64-pc-windows-msvc`, MSVC e Windows 11 SDK.

Se o linker der `LNK1104`, o caminho da pasta é longo demais (limite de 260 caracteres):
mova o projeto para um caminho curto ou defina `CARGO_TARGET_DIR`.

## Limitações

- `SetWindowCompositionAttribute` não é documentada; versões recentes do Windows 11 podem
  ignorar os fundos Transparente, Desfoque e Acrílico. A opacidade usa uma API documentada.
- Lively, Wallpaper Engine e TranslucentTB disputam os mesmos recursos: feche-os antes.
- O mesmo vídeo aparece em todos os monitores.
- A pausa automática considera só a janela em foco.
