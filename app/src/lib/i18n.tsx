import { createContext, useContext, useState, type ReactNode } from "react";

export type Lang = "es" | "en";
const dict = {
  es: {
    app: "VoidForge", tagline: "Borrado seguro · Formato · Recuperación",
    nav_devices: "Dispositivos", nav_wipe: "Borrado seguro", nav_format: "Formato", nav_recover: "Recuperación", nav_activity: "Actividad",
    mode_real: "MODO REAL", mode_dry: "SIMULACIÓN", helper_ok: "Helper conectado", helper_off: "Helper desconectado",
    refresh: "Actualizar", protected: "PROTEGIDO", free: "Disponible", system_disk: "Disco del sistema", mounted: "montado",
    pick_device: "Elige un dispositivo", pick_hint: "Los discos protegidos (sistema, EFI, swap, en uso) no se pueden seleccionar.",
    step_device: "Dispositivo", step_method: "Método", step_review: "Resumen", step_confirm: "Confirmar", step_run: "Ejecución",
    method: "Método de borrado", verify: "Verificación", verify_none: "Ninguna", verify_last: "Última pasada", verify_every: "Cada pasada",
    release: "Desmontar volúmenes automáticamente", next: "Siguiente", back: "Atrás", cancel: "Cancelar", start: "Iniciar",
    review_title: "Revisa lo que va a ocurrir", irreversible: "Esta operación es IRREVERSIBLE. Los datos no se podrán recuperar.",
    ack: "Entiendo que se destruirán todos los datos del dispositivo", type_label: "Escribe el id del disco o los 4 últimos caracteres del número de serie",
    countdown: "Comienza en", countdown_cancel: "Cancelar cuenta atrás", progress: "Progreso", speed: "Velocidad", eta: "Restante", pass: "Pasada",
    done_ok: "Completado", done_fail: "Falló", done_cancel: "Cancelado", pause: "Pausar", resume: "Reanudar", stop: "Detener",
    heatmap: "Mapa de calor del disco", heat_legend_todo: "pendiente", heat_legend_now: "escribiendo", heat_legend_done: "completado", heat_legend_bad: "bloque dañado",
    table: "Tabla de particiones", template: "Plantilla", full_format: "Formato completo (rellena de ceros antes)",
    recover_title: "Recuperación de datos", recover_ro: "Solo lectura: el origen nunca se modifica", scan: "Escanear", extract: "Extraer",
    dest: "Carpeta de destino", found: "archivos encontrados", quality: "Calidad", deleted: "borrado", carved: "tallado",
    lang: "Idioma", skip_link: "Saltar al contenido", dry_banner: "El helper está en modo simulación: no se escribirá nada.",
    real_banner: "Modo real activo: las operaciones modifican discos.", error: "Error", activity_empty: "Sin trabajos todavía.",
    forbidden_ui: "La interfaz nunca puede saltarse la protección del disco del sistema.", certificate: "Certificado",
  },
  en: {
    app: "VoidForge", tagline: "Secure wipe · Format · Recovery",
    nav_devices: "Devices", nav_wipe: "Secure wipe", nav_format: "Format", nav_recover: "Recovery", nav_activity: "Activity",
    mode_real: "REAL MODE", mode_dry: "DRY-RUN", helper_ok: "Helper connected", helper_off: "Helper disconnected",
    refresh: "Refresh", protected: "PROTECTED", free: "Available", system_disk: "System disk", mounted: "mounted",
    pick_device: "Pick a device", pick_hint: "Protected disks (system, EFI, swap, in use) cannot be selected.",
    step_device: "Device", step_method: "Method", step_review: "Review", step_confirm: "Confirm", step_run: "Run",
    method: "Wipe method", verify: "Verification", verify_none: "None", verify_last: "Last pass", verify_every: "Every pass",
    release: "Unmount volumes automatically", next: "Next", back: "Back", cancel: "Cancel", start: "Start",
    review_title: "Review what is about to happen", irreversible: "This operation is IRREVERSIBLE. The data cannot be recovered.",
    ack: "I understand that all data on the device will be destroyed", type_label: "Type the disk id or the last 4 characters of its serial number",
    countdown: "Starting in", countdown_cancel: "Cancel countdown", progress: "Progress", speed: "Speed", eta: "Remaining", pass: "Pass",
    done_ok: "Completed", done_fail: "Failed", done_cancel: "Cancelled", pause: "Pause", resume: "Resume", stop: "Stop",
    heatmap: "Disk heat map", heat_legend_todo: "pending", heat_legend_now: "writing", heat_legend_done: "done", heat_legend_bad: "bad block",
    table: "Partition table", template: "Template", full_format: "Full format (zero-fill first)",
    recover_title: "Data recovery", recover_ro: "Read-only: the source is never modified", scan: "Scan", extract: "Extract",
    dest: "Destination folder", found: "files found", quality: "Quality", deleted: "deleted", carved: "carved",
    lang: "Language", skip_link: "Skip to content", dry_banner: "The helper is in dry-run mode: nothing will be written.",
    real_banner: "Real mode is on: operations modify disks.", error: "Error", activity_empty: "No jobs yet.",
    forbidden_ui: "The UI can never bypass system-disk protection.", certificate: "Certificate",
  },
} as const;
export type Key = keyof typeof dict.es;

const Ctx = createContext<{ lang: Lang; setLang: (l: Lang) => void; t: (k: Key) => string }>({ lang: "es", setLang: () => {}, t: (k) => dict.es[k] });
export function I18nProvider({ children, initial }: { children: ReactNode; initial?: Lang }) {
  const [lang, setLang] = useState<Lang>(initial ?? (navigator.language?.startsWith("en") ? "en" : "es"));
  return <Ctx.Provider value={{ lang, setLang, t: (k) => dict[lang][k] }}>{children}</Ctx.Provider>;
}
export const useI18n = () => useContext(Ctx);
export const dictionaries = dict;
