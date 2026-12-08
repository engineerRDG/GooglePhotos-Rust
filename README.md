# Google Photos Native 0.2.0

Cliente gráfico Rust/egui, sem WebView2, Pake, Electron, Tauri ou navegador incorporado. O navegador externo é usado apenas para OAuth e seleção oficial de fotos do Google. Windows x64 (10/11). **Versão de código-fonte: não compilada neste ambiente.**

## Atualizar o repositório GitHub

1. Extraia o ZIP. Na raiz estarão `Cargo.toml`, `src/`, `COMPILAR.bat`, este README e `.github/workflows/rust.yml`.
2. No seu repositório GooglePhotos-Rust, substitua `Cargo.toml`, os arquivos de `src/` e o README pelos desta versão. Não envie seu JSON OAuth, arquivos de credenciais ou `target/`.
3. Se já existir o workflow **Windows x64**, pode mantê-lo: o nome do binário não mudou. Caso necessário, substitua `.github/workflows/rust.yml` pelo arquivo incluído. Não é necessário criar um segundo workflow.
4. Faça commit na branch `main`. Em Actions, abra a execução do workflow Windows x64. Se os testes e a compilação terminarem com sucesso, baixe `GooglePhotosNative-Windows-x64` na seção Artifacts e extraia `GooglePhotosNative.exe`.
5. Alternativamente, com Rust stable e Visual Studio Build Tools (Desktop development with C++) instalados, execute `COMPILAR.bat`.

## Entrar com Google

- Configure a Google Photos Picker API no projeto Google Cloud. Configure o consentimento OAuth (External, usuário de teste se necessário) e crie uma credencial **Desktop app**. Escopo: `https://www.googleapis.com/auth/photospicker.mediaitems.readonly`.
- No aplicativo, abra **Entrar com Google** no canto superior direito e escolha o JSON OAuth do tipo `installed`. O navegador padrão realizará a autenticação PKCE e retornará ao programa por loopback local.
- Marque **Manter login neste Windows** para guardar o refresh token e a configuração OAuth no Gerenciador de Credenciais do Windows, não em um JSON de configuração em texto simples. Na próxima abertura o programa tentará renovar o token. Se ele estiver expirado/revogado, faça login novamente. A opção Desconectar também tenta excluir a credencial salva localmente (não revoga a autorização no Google).
- Se o projeto OAuth estiver em modo Testing, os refresh tokens podem expirar em sete dias, conforme as regras do Google.
- Clique em **Importar do Google**, escolha fotos no navegador e volte ao aplicativo. Clique em **Concluir seleção**. Use **Mais fotos** para obter as páginas restantes. URLs de mídia expiram; **Atualizar seleção** tenta obter novas URLs da mesma sessão. Se a sessão expirar, importe de novo.
- A seleção oficial não permite listar a biblioteca inteira automaticamente ou ler os álbuns antigos da conta. A Library API permite apenas conteúdo criado pelo próprio aplicativo. Nenhuma integração não oficial foi incluída.

## Galeria e organização

- **Fotos**: miniaturas em grade, agrupadas por dia, mais recentes primeiro. Para conteúdo local, usa data de modificação do arquivo; para Google, a data de criação fornecida pela API.
- **Álbuns**: cartões com capa e quantidade de itens. Cada subpasta da biblioteca local é apresentada como um álbum. É possível importar uma exportação descompactada do Google Takeout com suas pastas de álbuns; não há integração com metadados JSON do Takeout, nem deduplicação de cópias.
- **Novo álbum**: coleções criadas no aplicativo. Selecione uma foto e use o menu de contexto para adicionar a um álbum existente ou criar outro. Botão direito no cartão de uma coleção personalizada permite excluí-la sem apagar arquivos. Dentro da coleção, o menu de contexto permite retirar a foto sem apagá-la.
- Os álbuns personalizados e favoritos **locais** são guardados por pasta de origem no `%LOCALAPPDATA%\GooglePhotosNative\catalogs`; reabra a mesma pasta para recuperá-los. O catálogo não copia imagens. Coleções e favoritos de itens Google são temporários, vinculados à seleção atual; não são sincronizados com a conta nem persistem ao trocar de biblioteca. Importar outra biblioteca substitui a visualização corrente.
- **Favoritos**, **Vídeos**: filtros da biblioteca atual. O aplicativo ainda não reproduz vídeos internamente. Vídeos locais não têm geração de miniaturas; podem ser abertos no player do sistema.
- **Pesquisar**: nome, data em formato ISO (ex.: 2026-12-08) ou pasta. Em Álbuns, pesquisa o título da coleção.
- **Zoom** da galeria, tema claro/escuro, limpeza do cache em Ajustes.

## Downloads

- Clique simples para selecionar a foto (contorno azul).
- Pressione **Shift+D** com uma foto selecionada, fora dos campos de texto; ou clique com botão direito e escolha **Baixar arquivo**. Também há botão de download na barra e na visualização ampliada.
- Duplo clique abre visualização; os botões Anterior/Próxima navegam dentro do filtro atual.
- Escolha o destino no diálogo. Para evitar sobrescrita acidental, o programa só cria arquivos novos; escolha um nome diferente se o destino já existir. Downloads são feitos em streaming e não mantêm o arquivo inteiro na RAM. Fotos do Google usam `=d`, vídeos `=dv`. O Google pode remover certos metadados da versão retornada.

## Desempenho

Renderização OpenGL via eframe/egui, uma thread de trabalho, fila limitada a 12 pedidos de miniatura, cache LRU limitado a 128 texturas de até 256 × 256 px (até 32 MiB de pixels RGBA; não é o uso total de RAM), visualização ampliada limitada a 1600 px, virtualização por linhas visíveis, decodificação com limites. Sem medições reais de RAM/CPU nesta versão.

## Validação e limitações

O código foi revisado estaticamente e o ZIP verificado. Não houve compilação Rust nem teste de interface, autenticação ou download no Windows neste ambiente. O workflow executa `cargo test` e `cargo build --release` para validar. Inclui testes para datas, agrupamento de linhas, URLs e filtros de arquivos. As dependências usam Rust stable. Se houver falha, consulte o log do primeiro passo com erro.

Referências:
- https://developers.google.com/photos/support/updates
- https://developers.google.com/photos/picker/guides/media-items
- https://developers.google.com/photos/picker/guides/sessions
- https://developers.google.com/identity/protocols/oauth2/native-app
