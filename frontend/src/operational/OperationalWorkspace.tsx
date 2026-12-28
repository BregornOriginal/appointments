/* eslint-disable react-hooks/set-state-in-effect */
import { useEffect, useState } from "react";
import { useAuth } from "../auth/AuthProvider";
import { useOperationalClinic } from "./OperationalClinicContext";
import {
  AssociationManagement,
  OwnServicesManagement,
  ProfessionalManagement,
  ServiceManagement,
} from "./ManagementViews";
import { ScheduleManagement } from "./ScheduleManagement";
import { DirectoryProfileEditor } from "./DirectoryProfileEditor";
import {
  AccountCreationForm,
  ProfessionalAccountManagement,
  StaffManagement,
} from "./StaffManagement";

export function OperationalWorkspace({ onCatalogChanged }: { onCatalogChanged?: () => void }) {
  const auth = useAuth();
  const context = useOperationalClinic();
  const [view, setView] = useState("overview");
  useEffect(() => setView("overview"), [context.selectedClinicId, auth.userId]);
  if (auth.status !== "authenticated") return null;
  if (!context.loading && !context.error && context.memberships.length === 0) return null;
  return (
    <section className="operational-workspace" aria-labelledby="operational-title">
      <header className="operational-header">
        <div>
          <p className="eyebrow">Espacio operativo</p>
          <h2 id="operational-title">
            {context.roles.length === 1 && context.roles[0] === "professional"
              ? "Espacio profesional"
              : "Gestión de clínica"}
          </h2>
        </div>
      </header>
      {context.loading && <p role="status">Cargando clínicas operativas…</p>}
      {context.error && <p role="alert">{context.error}</p>}
      {!context.loading && context.error && !context.clinic && (
        <>
          <p role="status">No hay una clínica operativa verificada.</p>
          <button type="button" onClick={context.refresh}>
            Reintentar
          </button>
        </>
      )}
      {context.memberships.length > 0 && (
        <>
          <label className="operational-selector">
            Clínica
            <select
              value={context.selectedClinicId ?? ""}
              onChange={(event) => context.selectClinic(event.target.value)}
            >
              <option value="">Seleccionar clínica</option>
              {context.memberships.map((membership) => (
                <option key={membership.clinic_id} value={membership.clinic_id}>
                  {context.clinicNames[membership.clinic_id] ?? membership.clinic_id}
                </option>
              ))}
            </select>
          </label>
          {context.clinic && context.selectedMembership && (
            <>
              <div className="operational-clinic-summary">
                <div>
                  <h3>{context.clinic.name}</h3>
                  <span className={`publication-status ${context.clinic.publication_status}`}>
                    {context.clinic.publication_status === "published" ? "Publicada" : "Borrador"}
                  </span>
                </div>
                <div className="role-list" aria-label="Roles efectivos">
                  {context.roles.map((role) => (
                    <span key={role} className="role-badge">
                      {role}
                    </span>
                  ))}
                </div>
              </div>
              <nav className="operational-nav" aria-label="Navegación operativa">
                <button
                  type="button"
                  className={view === "overview" ? "active" : undefined}
                  aria-current={view === "overview" ? "page" : undefined}
                  onClick={() => setView("overview")}
                >
                  Resumen
                </button>
                {context.capabilities.readProfessionals && (
                  <button
                    type="button"
                    className={view === "professionals" ? "active" : undefined}
                    aria-current={view === "professionals" ? "page" : undefined}
                    onClick={() => setView("professionals")}
                  >
                    Profesionales
                  </button>
                )}
                {context.capabilities.readServices && (
                  <button
                    type="button"
                    className={view === "services" ? "active" : undefined}
                    aria-current={view === "services" ? "page" : undefined}
                    onClick={() => setView("services")}
                  >
                    Servicios
                  </button>
                )}
                {context.capabilities.readOwnServices && context.professionalId && (
                  <button
                    type="button"
                    className={view === "own-services" ? "active" : undefined}
                    aria-current={view === "own-services" ? "page" : undefined}
                    onClick={() => setView("own-services")}
                  >
                    Mis servicios
                  </button>
                )}
                {context.capabilities.readAssociations && (
                  <button
                    type="button"
                    className={view === "associations" ? "active" : undefined}
                    aria-current={view === "associations" ? "page" : undefined}
                    onClick={() => setView("associations")}
                  >
                    Asociaciones
                  </button>
                )}
                {(context.capabilities.readAllSchedules ||
                  (context.capabilities.readOwnSchedule && context.professionalId)) && (
                  <button
                    type="button"
                    className={view === "schedules" ? "active" : undefined}
                    aria-current={view === "schedules" ? "page" : undefined}
                    onClick={() => setView("schedules")}
                  >
                    {context.capabilities.readOwnSchedule && !context.capabilities.readAllSchedules
                      ? "Mi horario"
                      : "Horarios"}
                  </button>
                )}
                {context.capabilities.listMemberships && (
                  <button
                    type="button"
                    className={view === "staff" ? "active" : undefined}
                    aria-current={view === "staff" ? "page" : undefined}
                    onClick={() => setView("staff")}
                  >
                    Personal
                  </button>
                )}
              </nav>
              {context.roles.includes("professional") && !context.professionalId && (
                <p role="status">Tu cuenta no está vinculada a un profesional en esta clínica.</p>
              )}
              {context.professionalError && <p role="alert">{context.professionalError}</p>}
              {view === "overview" && (
                <section className="management-view" aria-labelledby="overview-title">
                  <h3 id="overview-title">Operational overview</h3>
                  <p>Use the navigation above to manage the verified clinic scope.</p>
                  <p>
                    This workspace shows persisted operational data only; it does not fabricate
                    metrics.
                  </p>
                  <DirectoryProfileEditor
                    key={`${auth.userId}:${context.clinic.id}`}
                    clinicId={context.clinic.id}
                    canEdit={context.roles.includes("owner")}
                  />
                </section>
              )}
              {view === "professionals" && <ProfessionalManagement onChanged={onCatalogChanged} />}
              {view === "services" && <ServiceManagement onChanged={onCatalogChanged} />}
              {view === "own-services" && <OwnServicesManagement />}
              {view === "associations" && <AssociationManagement onChanged={onCatalogChanged} />}
              {view === "schedules" && <ScheduleManagement onCatalogChanged={onCatalogChanged} />}
              {view === "staff" && (
                <>
                  <StaffManagement onChanged={onCatalogChanged} />
                  <AccountCreationForm />
                  <ProfessionalAccountManagement />
                </>
              )}
            </>
          )}
        </>
      )}
    </section>
  );
}
