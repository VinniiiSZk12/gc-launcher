# GC Launcher

Launcher independente para Assetto Corsa, desenvolvido em Rust com foco em execução em ambientes Windows compatíveis com Wine e emuladores Android.

## Estado atual

O projeto está em desenvolvimento e ainda não oferece paridade funcional com o Content Manager.

### Implementado

- Interface principal em egui, com navegação, painel inicial, bibliotecas, Quick Drive, configurações e áreas de conteúdo.
- Detecção automática da instalação pela pasta do executável ou por uma pasta pai.
- Scanner local de carros e pistas, incluindo identificadores, metadados básicos, estado ativado/desativado, skins e layouts.
- Pesquisa, filtros, ordenação e favoritos nas bibliotecas.
- Painéis de detalhes alimentados pelo scanner local.
- Seletores do Quick Drive conectados aos carros, skins, pistas e layouts encontrados.
- Persistência local de favoritos, seleções e modo de sessão.
- Detecção preliminar do Custom Shaders Patch e leitura da versão no manifesto.
- Log local ao lado do executável.
- Build automatizado Windows x64 e testes unitários no GitHub Actions.

### Ainda não implementado

- Criação e inicialização real de sessões do Assetto Corsa.
- Gravação de race.ini, assists.ini, video.ini e demais arquivos de configuração.
- Leitura e gravação dinâmica das configurações INI do CSP.
- Instalador transacional de mods, downloads e gerenciamento de conflitos.
- Bibliotecas completas de clima, showrooms e aplicativos.
- Pré-visualizações de carros e mapas de pistas, setups e especificações técnicas completas.

Os controles que ainda não possuem integração com arquivos do jogo são apresentados como demonstrativos ou indisponíveis. A interface não deve ser interpretada como indicação de que essas operações já funcionam.

## Como obter o executável

1. Abra a aba **Actions** deste repositório.
2. Selecione a execução mais recente de **Build GC Launcher**.
3. Aguarde o workflow terminar com sucesso.
4. Baixe o artefato **gc-launcher-windows-x64**.

O artefato fica disponível por 14 dias após cada execução.

## Como testar

Coloque `gc-launcher.exe` na pasta principal do Assetto Corsa, junto de `acs.exe`, e execute-o pelo ambiente desejado.

O scanner faz a leitura local ao iniciar e novamente quando a opção de atualizar é acionada. Favoritos e seleções são mantidos no armazenamento local do eframe.

## Desenvolvimento local

Requer Rust estável instalado:

```powershell
cargo fmt --all -- --check
cargo test
cargo check
cargo build --release
```

## Plataforma-alvo

Windows x64 (MSVC), visando execução em camadas de compatibilidade como Wine. Compatibilidade real com GameHub, Winlator e instalações específicas do Assetto Corsa precisa ser validada em dispositivos de destino.

## Aviso

GC Launcher é um projeto independente, não afiliado nem endossado pela Kunos Simulazioni ou pelo projeto Content Manager.
