# Google Photos Native 0.1.0 — Windows x64

Reimplementação independente, em Rust, de um visualizador inspirado no Google Fotos.
Não utiliza Pake, Tauri, Electron, WebView2, Chromium embutido, Node.js ou Python.

**Estado:** código-fonte inicial, não compilado ou executado no ambiente em que foi criado. Não é uma versão binária validada. A integração Picker precisa de teste real com credenciais próprias. Não contém credenciais.

## O que foi implementado no código

- Galeria nativa egui/eframe com OpenGL, miniaturas redimensionáveis e tema claro/escuro.
- Busca nos nomes, data da mídia remota ou caminho de pasta local; filtros de fotos e vídeos.
- Leitura recursiva de pastas locais (incluindo exportações descompactadas do Takeout), até 100 mil arquivos, ordenadas por modificação. JPEG, PNG, WebP, GIF (quadro estático), BMP; vídeos locais abrem no player externo. Sem interpretação de metadados JSON do Takeout.
- OAuth de aplicativo desktop com PKCE S256, state aleatório e callback somente em 127.0.0.1. Login no navegador padrão do Windows, nunca em navegador embutido. Tokens mantidos somente em RAM, com renovação durante a execução.
- Google Photos Picker: criação de sessão, abertura da seleção, consulta manual e listagem paginada (100 por solicitação). Botão para renovar URLs temporárias relendo a primeira página; para as restantes, use Mais fotos novamente.
- Visualização ampliada até 1600 px; download solicitado pelo usuário, sem sobrescrever arquivo existente. Vídeos da nuvem: salvar e reproduzir em player externo.
- Cache de até 128 texturas de miniaturas de 256 px, fila de 12 trabalhos, lista virtualizada e um worker. A interface não executa requisições HTTP nem decodificação de imagens na thread gráfica.
- Sem telemetria própria, sem gravação de token, sem extração de cookies. Não envie credenciais a terceiros. Sessão encerrada no botão Desconectar; se fechar a janela sem desconectar, a sessão remota expira conforme o Google.

## Limitações importantes

O Google alterou a API em 31/03/2025. O Picker permite acessar somente mídias explicitamente selecionadas. Não é possível listar automaticamente toda a biblioteca pessoal por essa API, acessar álbuns, favoritos, pessoas ou busca semântica global, nem reproduzir o site integralmente. URLs de mídia são temporárias (aproximadamente 60 min); a sessão também expira. A API Library só oferece acesso a conteúdo criado pelo próprio aplicativo. Nenhuma API privada é implementada nesta versão. Para navegar em todas as fotos sem WebView, a alternativa implementada é abrir uma exportação local do Google Takeout; ela não se sincroniza automaticamente com a nuvem. Não há upload, exclusão, edição de imagens, sincronização, reprodução de vídeo embutida, cache persistente ou interpretação de EXIF. HEIC/RAW não são suportados.

Desempenho e compatibilidade com Windows 10 IoT Enterprise LTSC e GPU Intel UHD ainda não medidos/testados. OpenGL e driver gráfico atualizado são necessários. A quantidade de memória total depende também do sistema gráfico e dos decodificadores. Não confundir a capacidade do cache com o total de RAM do processo.

## Compilar no Windows (primeira vez)

1. Instale Rust estável x64: https://rustup.rs/ (toolchain x86_64-pc-windows-msvc).
2. Se necessário, instale Visual Studio Build Tools com **Desktop development with C++** e Windows SDK: https://visualstudio.microsoft.com/visual-cpp-build-tools/ .
3. Extraia este ZIP em uma pasta gravável, por exemplo `C:\GooglePhotosNative`.
4. Execute `COMPILAR.bat`. O script faz `cargo test`, `cargo build --release` e copia o executável para a pasta `dist`. É necessária internet para baixar dependências na primeira compilação. Feche e reabra o terminal depois de instalar Rust, se necessário.
5. Se tudo compilar, abra `dist\GooglePhotosNative.exe`. Se houver erro, consulte as mensagens do Cargo. O build não foi validado previamente.

Para compilar manualmente:

```powershell
cargo test
cargo build --release
.\target\release\google-photos-native.exe
```

### Sem instalar Rust: GitHub Actions

Crie um repositório vazio (pode ser privado), envie o conteúdo da pasta incluindo `.github/workflows/build.yml`, abra Actions > Windows x64 > Run workflow. O workflow executa os testes e compila no runner Windows. Se passar, baixe o artifact `GooglePhotosNative-Windows-x64` ao final do run. O workflow ainda não foi executado. Não envie JSON OAuth, tokens ou fotos ao repositório.

## Conectar o Google Fotos

1. Acesse https://console.cloud.google.com/ e crie um projeto.
2. Em APIs e serviços > Biblioteca, habilite **Google Photos Picker API** (https://console.cloud.google.com/apis/library/photospicker.googleapis.com).
3. Em Google Auth Platform configure Branding, Audience (externo, se conta pessoal) e Data Access. Em modo de teste, adicione seu próprio e-mail como usuário de teste.
4. Em Clients, crie um cliente OAuth do tipo **Desktop app / Aplicativo para computador**. Baixe o JSON (contendo a chave `installed`). O escopo usado é `https://www.googleapis.com/auth/photospicker.mediaitems.readonly`.
5. No aplicativo, clique **Conectar Google**, selecione o JSON local, autorize no navegador padrão e retorne à janela.
6. Clique **Selecionar no Google**, escolha fotos/vídeos na página de seleção oficial e finalize. Volte ao programa e clique **Concluir seleção**. Se ainda não tiver terminado, faça isso no navegador antes de tentar novamente.
7. Use **Mais fotos** para carregar páginas seguintes e clique em uma miniatura para ver a imagem maior ou salvar. Se as URLs expirarem, use **Atualizar seleção**; se a sessão expirou, faça uma nova seleção.
8. Para fechar a sessão de mídia, use **Desconectar**. Para remover a autorização OAuth da conta, use https://myaccount.google.com/connections .

Para a biblioteca local, use **Abrir pasta**, inclusive a pasta descompactada de https://takeout.google.com/ (selecione Google Fotos na exportação). Não é necessário login para esse modo.

## Estrutura

- `src/main.rs`: interface nativa, paginação visual, busca, cache de texturas.
- `src/google.rs`: cliente HTTPS, OAuth PKCE, sessão, paginação e mídia.
- `src/model.rs`: modelo e indexação de arquivos locais.
- `src/worker.rs`: tarefas de I/O, decodificação com limites e gravação de arquivos.
- `Cargo.toml`: dependências e otimização release.
- `COMPILAR.bat`: testes e compilação local; `.github/workflows/build.yml`: compilação no GitHub.

## Referências

- https://github.com/engineerRDG/Pake (arquitetura do original, não reutilizada no código novo).
- https://developers.google.com/photos/support/updates
- https://developers.google.com/photos/picker/guides/sessions
- https://developers.google.com/photos/picker/guides/media-items
- https://developers.google.com/identity/protocols/oauth2/native-app

Validação realizada na preparação: inspeção estática dos arquivos originais e do código criado, verificação de integridade do ZIP e dos manifests. Não houve compilação, teste de unidade executado nem autenticação real, pois o ambiente não tinha Rust/Cargo, Windows nem acesso à rede para instalar a toolchain. Os testes incluídos verificam filtro local, comprimento do PKCE e restrição dos URLs de mídia.
