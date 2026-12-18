use eframe::egui;

use crate::core::ac_root::{self, AcInstallation};

pub struct GcLauncherApp {
    installation: Option<AcInstallation>,
    status: String,
    selected_page: Page,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Cars,
    Tracks,
    QuickDrive,
    Settings,
}

impl GcLauncherApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let (installation, status) = match ac_root::detect() {
            Some(found) => (Some(found), "Assetto Corsa detectado.".to_owned()),
            None => (
                None,
                "Pasta do Assetto Corsa não encontrada ao lado do launcher.".to_owned(),
            ),
        };

        Self {
            installation,
            status,
            selected_page: Page::Home,
        }
    }

    fn refresh_detection(&mut self) {
        self.installation = ac_root::detect();
        self.status = if self.installation.is_some() {
            "Verificação concluída: instalação encontrada.".into()
        } else {
            "Não encontrei uma instalação válida nesta pasta ou na pasta pai.".into()
        };
    }

    fn nav_button(ui: &mut egui::Ui, current: &mut Page, page: Page, label: &str) {
        if ui.selectable_label(*current == page, label).clicked() {
            *current = page;
        }
    }
}

impl eframe::App for GcLauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("top_bar")
            .exact_height(58.0)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.heading("GC");
                    ui.label("LAUNCHER");
                    ui.separator();
                    ui.label("Assetto Corsa");
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            if ui.button("Atualizar detecção").clicked() {
                                self.refresh_detection();
                            }
                        },
                    );
                });
            });

        egui::SidePanel::left("navigation")
            .resizable(false)
            .default_width(205.0)
            .show(ctx, |ui| {
                ui.add_space(12.0);
                ui.heading("Biblioteca");
                ui.add_space(8.0);
                Self::nav_button(ui, &mut self.selected_page, Page::Home, "Visão geral");
                Self::nav_button(ui, &mut self.selected_page, Page::Cars, "Carros");
                Self::nav_button(ui, &mut self.selected_page, Page::Tracks, "Pistas");

                ui.add_space(16.0);
                ui.heading("Jogar");
                Self::nav_button(
                    ui,
                    &mut self.selected_page,
                    Page::QuickDrive,
                    "Quick Drive",
                );

                ui.add_space(16.0);
                ui.heading("Launcher");
                Self::nav_button(
                    ui,
                    &mut self.selected_page,
                    Page::Settings,
                    "Configurações",
                );

                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.separator();
                    ui.label("GC Launcher · 0.1.0");
                    ui.label("Desenvolvimento inicial");
                });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(10.0);
            match self.selected_page {
                Page::Home => self.home_page(ui),
                Page::Cars => {
                    ui.heading("Carros");
                    ui.label("A biblioteca de carros será implementada na próxima etapa.");
                }
                Page::Tracks => {
                    ui.heading("Pistas");
                    ui.label("A biblioteca de pistas e layouts será implementada na próxima etapa.");
                }
                Page::QuickDrive => {
                    ui.heading("Quick Drive");
                    ui.label("A configuração de sessões será implementada após a biblioteca.");
                }
                Page::Settings => {
                    ui.heading("Configurações");
                    ui.label("As configurações locais serão adicionadas nesta etapa.");
                }
            }
        });
    }
}

impl GcLauncherApp {
    fn home_page(&mut self, ui: &mut egui::Ui) {
        ui.heading("Visão geral");
        ui.add_space(8.0);
        ui.label(&self.status);
        ui.add_space(16.0);

        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_min_width(480.0);
            ui.heading("Instalação do Assetto Corsa");

            match &self.installation {
                Some(ac) => {
                    ui.colored_label(
                        egui::Color32::from_rgb(90, 190, 120),
                        "Instalação identificada",
                    );
                    ui.label(format!("Pasta: {}", ac.root.display()));
                    ui.label(format!("Executável: {}", ac.executable.display()));
                    ui.label(format!("Carros: {}", ac.car_count));
                    ui.label(format!("Pistas: {}", ac.track_count));
                    ui.label(format!(
                        "CSP: {}",
                        if ac.has_csp { "Detectado" } else { "Não detectado" }
                    ));
                }
                None => {
                    ui.colored_label(
                        egui::Color32::LIGHT_RED,
                        "Instalação não identificada",
                    );
                    ui.label(
                        "Coloque o GC Launcher na pasta principal do Assetto Corsa, junto de acs.exe.",
                    );
                    ui.label(
                        "A detecção automática será ampliada nas próximas etapas.",
                    );
                }
            }
        });
    }
}
