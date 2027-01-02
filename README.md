# Kitsune

Personalização da área de trabalho do Windows 11, em Rust: vídeo ou imagem como wallpaper,
skins no formato do Rainmeter e estilo da barra de tarefas.

| Pacote | O que faz |
| --- | --- |
| `core-win32` | Camada atrás dos ícones, barra de tarefas, tela cheia, `config.json`, leitor de skins e miniaturas |
| `skin-render` | Lê os valores e desenha as skins; usado pelo daemon e pela prévia, que por isso ficam iguais |
| `wallpaper-daemon` | Roda em segundo plano com ícone na bandeja; toca o vídeo ou mostra a imagem e desenha as skins |
| `config-ui` | Janela em egui com a prévia da área de trabalho: salva o `config.json` e avisa (ou inicia) o daemon |

## Usar

Compile com `cargo build --release` e abra `target\release\config-ui.exe`. Os dois `.exe`
precisam ficar na mesma pasta; `config.json`, `daemon.log`, `skins-positions.json` e a pasta
`skins` são criados ao lado deles. Para pausar ou sair, use o ícone na bandeja.

Wallpapers: MP4, M4V, MOV, WMV, JPG, PNG, BMP, WebP e TIFF.

Com mais de um monitor, a aba Wallpaper deixa repetir o mesmo em todos, estender um só por todos
eles ou escolher um para cada (selecione o monitor embaixo da prévia). Com vários vídeos, só o
primeiro tem som.

A tela de bloqueio aceita os mesmos arquivos, mas de um vídeo fica só uma imagem parada: o
Windows não permite vídeo ali. Para voltar à anterior, use as Configurações do Windows.

Requisitos: Rust `stable-x86_64-pc-windows-msvc`, MSVC e Windows 11 SDK.

Se o linker der `LNK1104`, o caminho da pasta é longo demais (limite de 260 caracteres):
mova o projeto para um caminho curto ou defina `CARGO_TARGET_DIR`.

## Versões e instalador

O trabalho do dia a dia fica na branch `develop`. Para lançar uma versão:

1. Aumente `version` em `[workspace.package]`, no `Cargo.toml`, e rode `cargo build` para
   atualizar o `Cargo.lock`.
2. Abra um PR de `develop` para `main`. O GitHub Actions testa, compila e deixa o instalador nos
   artefatos da execução; se a versão já foi publicada, ele falha e avisa.
3. Faça o merge. O Actions cria a tag `vX.Y.Z` e publica o release com o instalador.

Ao abrir, o Kitsune consulta o último release no GitHub e, se houver um mais novo, mostra
"Atualizar para x.y.z" ao lado do nome. Um clique baixa o instalador, atualiza na mesma pasta e
reabre o app. Por isso o repositório precisa continuar público e o instalador precisa manter o
nome `Kitsune-Setup-x.y.z.exe`.

Para gerar o instalador neste computador, com o [Inno Setup 6](https://jrsoftware.org/isinfo.php):
compile com `cargo build --release` e rode `ISCC /DAppVersion=x.y.z installer\kitsune.iss`. Ele sai
em `dist`. A instalação é só para o usuário atual, não pede administrador, e desinstalar mantém a
configuração e as skins.

## Skins

Na aba Skins, "Adicionar skin" abre a galeria: clique numa para pôr na tela. O seletor "Ajustando"
mostra qual delas os controles mudam: visual completo, sem fundo ou só os
números, tamanho, opacidade e tudo o que estiver em `[Variables]` no `.ini` (cores, fontes,
números e textos). O arquivo da skin não é alterado: os ajustes ficam no `config.json`. Na
prévia, arraste as skins ou use as setas do teclado (com Shift, de 1 em 1 pixel).

Para usar uma skin do Rainmeter, coloque a pasta dela em `skins` e clique em "Atualizar" na galeria.

### Fazer a sua

"Criar a minha", no fim da galeria, abre um modelo comentado ([skins/modelo.ini](skins/modelo.ini));
"Fazer uma cópia" parte de uma skin pronta. Salve o arquivo e a prévia muda na hora; "Aplicar" leva
para a área de trabalho. Cada valor em `[Variables]` vira um controle no painel. As skins em `skins/Kitsune` e `skins/Lofi` servem de exemplo.

Fontes em `@Resources/Fonts` são carregadas sem instalar nada no Windows e ficam disponíveis
para todas as skins. As da pasta Lofi (DotGothic16, Monoton, Pixelify Sans, Poiret One, Reenie
Beanie e Shrikhand) vêm do Google Fonts sob a SIL Open Font License, com a licença ao lado de
cada uma.

É suportado um subconjunto do Rainmeter:

- **Measures:** Time, CPU, PhysicalMemory, SwapMemory, FreeDiskSpace, NetIn, NetOut, Uptime,
  Calc e String, com MinValue, MaxValue, InvertMeasure e Substitute.
- **Meters:** String, Bar, Image, Roundline e Shape (Rectangle, Ellipse e Line).
- **Geral:** variáveis, `@Include`, `#@#`, MeterStyle, fórmulas e posições relativas (`r`/`R`).
- **Textos:** StringEffect (Shadow e Border), Angle e InlineSetting CharacterSpacing.

Não há suporte a plugins, WebParser, scripts Lua, ações de clique, bangs nem instalação de
`.rmskin`. O que a skin usa e não é suportado aparece na aba Skins e no `daemon.log`.

## Limitações

- `SetWindowCompositionAttribute` não é documentada; versões recentes do Windows 11 podem
  ignorar os fundos Transparente, Desfoque e Acrílico. A opacidade usa uma API documentada.
- Lively, Wallpaper Engine e TranslucentTB disputam os mesmos recursos: feche-os antes.
- Na prévia, vídeos aparecem parados e a barra de tarefas é uma aproximação.
- A pausa automática considera só a janela em foco e pausa os vídeos de todos os monitores.
