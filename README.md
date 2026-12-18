# GC Launcher

Launcher independente para Assetto Corsa, desenvolvido em Rust com foco em execução em ambientes Windows compatíveis com Wine e emuladores Android.

## Estado atual

Esta é a fundação do projeto, não uma versão funcional completa do Content Manager.

- Interface inicial em egui.
- Detecção automática da instalação pela pasta do próprio executável ou pela pasta pai.
- Contagem inicial de carros e pistas.
- Detecção preliminar de CSP.
- Log local ao lado do executável.
- Build automatizado para Windows x64 via GitHub Actions.

## Como obter o executável

1. Abra a aba **Actions** deste repositório.
2. Selecione a execução mais recente de **Build GC Launcher**.
3. Aguarde o workflow terminar com sucesso.
4. Baixe o artefato **gc-launcher-windows-x64**.

O artefato fica disponível por 14 dias após cada execução.

## Como testar

Coloque `gc-launcher.exe` na pasta principal do Assetto Corsa, junto de `acs.exe`, e execute-o pelo ambiente desejado.

O projeto ainda está em desenvolvimento. A detecção e a interface iniciais não significam que recursos de gerenciamento de conteúdo, instalação de mods ou configuração de corridas já estejam implementados.

## Desenvolvimento local

Requer Rust estável instalado:

```powershell
cargo fmt --all -- --check
cargo check
cargo build --release
```

## Plataforma-alvo

Windows x64 (MSVC), visando execução em camadas de compatibilidade como Wine. Compatibilidade real com GameHub, Winlator e instalações específicas do Assetto Corsa precisa ser validada em dispositivos de destino.

## Aviso

GC Launcher é um projeto independente, não afiliado nem endossado pela Kunos Simulazioni ou pelo projeto Content Manager.
