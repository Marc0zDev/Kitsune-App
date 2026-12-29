# Kitsune

Personalização da área de trabalho do Windows 11, em Rust: vídeo ou imagem como wallpaper,
skins no formato do Rainmeter e estilo da barra de tarefas.

| Pacote | O que faz |
| --- | --- |
| `core-win32` | Camada atrás dos ícones, barra de tarefas, tela cheia, `config.json`, leitor de skins e miniaturas |
| `wallpaper-daemon` | Roda em segundo plano com ícone na bandeja; toca o vídeo ou mostra a imagem e desenha as skins |
| `config-ui` | Janela em egui: salva o `config.json`, avisa (ou inicia) o daemon e fecha |

## Usar

Compile com `cargo build --release` e abra `target\release\config-ui.exe`. Os dois `.exe`
precisam ficar na mesma pasta; `config.json`, `daemon.log`, `skins-positions.json` e a pasta
`skins` são criados ao lado deles. Para pausar ou sair, use o ícone na bandeja.

Wallpapers: MP4, M4V, MOV, WMV, JPG, PNG, BMP, WebP e TIFF.

Requisitos: Rust `stable-x86_64-pc-windows-msvc`, MSVC e Windows 11 SDK.

Se o linker der `LNK1104`, o caminho da pasta é longo demais (limite de 260 caracteres):
mova o projeto para um caminho curto ou defina `CARGO_TARGET_DIR`.

## Skins

Coloque a pasta da skin em `skins` e clique em "Atualizar lista". Depois de editar um `.ini`,
"Aplicar" recarrega. As skins em `skins/Kitsune` servem de exemplo.

É suportado um subconjunto do Rainmeter:

- **Measures:** Time, CPU, PhysicalMemory, SwapMemory, FreeDiskSpace, NetIn, NetOut, Uptime,
  Calc e String, com MinValue, MaxValue, InvertMeasure e Substitute.
- **Meters:** String, Bar, Image, Roundline e Shape (Rectangle, Ellipse e Line).
- **Geral:** variáveis, `@Include`, `#@#`, MeterStyle, fórmulas e posições relativas (`r`/`R`).

Não há suporte a plugins, WebParser, scripts Lua, ações de clique, bangs nem instalação de
`.rmskin`. O que a skin usa e não é suportado aparece na aba Skins e no `daemon.log`.

## Limitações

- `SetWindowCompositionAttribute` não é documentada; versões recentes do Windows 11 podem
  ignorar os fundos Transparente, Desfoque e Acrílico. A opacidade usa uma API documentada.
- Lively, Wallpaper Engine e TranslucentTB disputam os mesmos recursos: feche-os antes.
- O mesmo wallpaper aparece em todos os monitores.
- A pausa automática considera só a janela em foco.
