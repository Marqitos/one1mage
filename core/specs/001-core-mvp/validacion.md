# Validación final — Spec 001

Fecha: 2026-12-27

## Resultado

- `cargo test`: 129 tests pasan.
- `cargo clippy -- -D warnings`: pasa.
- `cargo fmt -- --check`: pasa.
- Demo manual ejecutada desde `core/`:
  - imagen válida: abre el visor y usa `Direct2DComposition`;
  - ruta inexistente: muestra el error por consola;
  - extensión no soportada: abre la ventana con el texto de formato;
  - sin argumento: muestra el uso por consola.

## Cobertura RF a RF

| RF | Evidencia | Resultado |
| --- | --- | --- |
| RF-1 | `supported_image_extensions_are_case_insensitive`, `image_extensions_return_their_mime_type` | OK |
| RF-2 | `existing_file_opens_the_viewer`; demo válida | OK |
| RF-3 | `image_destination_rect...`, `decode_scaled_fits...` | OK |
| RF-4 | `decode_scaled_does_not_enlarge_a_small_image` | OK |
| RF-5 | `gdi_destination_rect...`, `image_area_keeps_margins...` | OK |
| RF-6 | `close_button_hit_area_is_the_visible_quarter_circle`; cierre por `WM_LBUTTONUP` | OK |
| RF-7 | `window_status_returns_the_expected_visible_text`; loader envía `Scaled` | OK |
| RF-8 | `run_message_loop_returns_after_a_quit_message`; cierre disponible durante carga | OK |
| RF-9 | `begin_load_sends_a_decoded_image_for_a_valid_fixture` | OK |
| RF-10 | `missing_path_shows_not_found_message`; demo ruta inexistente | OK |
| RF-11 | `unsupported_extension_detection_requires_an_existing_file`; demo `.yaml` | OK |
| RF-12 | `decode_full_returns_error_for_corrupt_content`; loader corrupto | OK |
| RF-13 | `MessageBoxRunner::run` devuelve error después de cerrar el mensaje | OK |
| RF-14 | `no_image_argument_shows_usage_message`; demo sin argumento | OK |
| RF-15 | `window_new_executes_the_native_creation_path`; `WindowConfig::default` | OK |
| RF-16 | Direct2D limpia con alpha 0,5; GDI pinta fondo negro | OK |
| RF-17 | `close_button_hit_area...`; dibujo del cuarto de círculo y X | OK |
| RF-18 | `real_window_hit_testing_covers_edges_title_and_client_area`; cursor mano | OK |
| RF-19 | `app_window_records_failures_and_reports_sizes` | OK |
| RF-20 | `preferred_direct2d_backend_creates_direct2d_without_composition` | OK |
| RF-21 | `preferred_gdi_backend_creates_a_gdi_renderer`; GDI dibuja la imagen | OK |
| RF-22 | `force_software_rejects_an_invalid_hwnd`; `RendererFactory` falla sin backend | OK |
| RF-23 | `file_info_resolves_a_bare_filename_against_current_directory` | OK |
| RF-24 | `open_database_returns_null_when_path_invalid`; fallback a memoria | OK |
| RF-25 | `client_size_and_update_size...`; resize/DPI durante carga | OK |
| RF-26 | `cached_preview_is_the_first_paint_for_a_probable_candidate` | OK |
| RF-27 | `first_open_generates_a_loadable_cached_preview_after_verification` | OK |
| RF-28 | `hash_mismatch_replaces_the_cached_preview_with_the_decoded_image` | OK |
| RF-29 | `save_thumbnail_only_accepts_exactly_64x64` | OK |
| RF-30 | `begin_load_sends_a_decoded_image_for_a_valid_fixture`; preview transitoria condicionada a caché Windows | OK |
| RF-31 | Loader continúa sin thumbnail; fixture válido llega a `Complete` | OK |
| RF-32 | `storing_a_verified_image_updates_its_partial_hash_association` | OK |
| RF-33 | `cached_preview_reuses_within_fifteen_percent_only` | OK |
| RF-34 | `several_image_arguments_use_only_the_first` | OK |
| RF-35 | `save_thumbnail_only_accepts_exactly_64x64` rechaza tamaños menores | OK |
| RF-36 | `decode_full_returns_the_original_dimensions_and_rgba_image`; completa retenida | OK |
| RF-37 | `classify_ancestors`, `console_launch_reports...` | OK |

## RNF

- Lectura en una sola pasada: `read_prefix_leaves_the_remaining_file_bytes_unread`.
- Idioma por defecto español y fallback español: `app_config_default`,
  `spanish_and_unsupported_languages_resolve_their_expected_text`.
- Mensajes en español: revisión de las rutas de usuario y tests.
