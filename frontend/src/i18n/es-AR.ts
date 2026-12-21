export const esAR = {
  app: {
    badge: "Fase 1.0 · Fundaciones",
    title: "Plataforma de Turnos de Kinesiología y Rehabilitación",
    subtitle:
      "Base técnica inicial preparada para los portales de pacientes, instituciones y administración en Argentina."
  },
  portals: {
    patient: {
      title: "Portal de Pacientes",
      description:
        "Descubrimiento público de clínicas verificadas, registro de pacientes mayores de 18 años y gestión de turnos propios."
    },
    institutional: {
      title: "Portal Institucional",
      description:
        "Registro institucional, gestión de membresías (titular y secretaría), profesionales, servicios, agendas y turnos."
    },
    admin: {
      title: "Portal Administrativo",
      description:
        "Aprobación y supervisión de organizaciones, gobierno de cuentas y auditoría de acciones sensibles."
    }
  },
  status: {
    note: "Los flujos de registro, autenticación por sesiones y gestión de turnos se implementarán a partir de la Fase 1.1."
  }
} as const;

export type TranslationDictionary = typeof esAR;
