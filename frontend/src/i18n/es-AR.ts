export const esAR = {
  app: {
    badge: "Argentina · Kinesiología y Rehabilitación",
    title: "Plataforma de Turnos de Kinesiología y Rehabilitación",
    subtitle:
      "Descubrí clínicas verificadas, gestioná tu cuenta de paciente, administrá tu organización y catálogo profesional desde una única plataforma."
  },
  nav: {
    home: "Inicio",
    patientPortal: "Portal de Pacientes",
    institutionalPortal: "Portal Institucional",
    adminPortal: "Portal Administrativo",
    accountSecurity: "Mi Cuenta y Sesiones",
    login: "Ingresar",
    register: "Crear cuenta",
    logout: "Cerrar sesión"
  },
  portals: {
    patient: {
      title: "Portal de Pacientes",
      description:
        "Descubrimiento público de clínicas verificadas, registro de pacientes mayores de 18 años, gestión de perfil, documentos legales y sesiones."
    },
    institutional: {
      title: "Portal Institucional",
      description:
        "Registro institucional, gestión de membresías (titular y secretaría), configuración de clínica, profesionales y servicios."
    },
    admin: {
      title: "Portal Administrativo",
      description:
        "Aprobación y supervisión de organizaciones, gobierno de cuentas y auditoría de acciones sensibles."
    }
  },
  accountTypes: {
    patient: "Paciente",
    clinic_staff: "Personal Institucional",
    platform_staff: "Administrador de Plataforma"
  },
  orgStatuses: {
    draft: "Borrador",
    pending_review: "En revisión",
    approved: "Aprobada",
    rejected: "Rechazada",
    suspended: "Suspendida",
    closed: "Cerrada"
  },
  status: {
    note: "Fases 1 a 4 activas: IAM con sesiones revocables, organizaciones, clínicas, profesionales, servicios, agendas y disponibilidad."
  }
} as const;

export type TranslationDictionary = typeof esAR;
