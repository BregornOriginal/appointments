/* eslint-disable react-hooks/set-state-in-effect */
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useAuth } from "../auth/AuthProvider";
import { bindAuth } from "../auth/authClient";
import {
  ApiError,
  createAppointment,
  getAvailability,
  getClinic,
  listAppointments,
  listClinics,
  getProfile,
  saveProfile,
} from "../api/client";
import type { PatientProfileInput } from "../types/profile";
import { PlatformAdministration } from "../platform/PlatformAdministration";
import { OperationalClinicProvider } from "../operational/OperationalClinicContext";
import { OperationalWorkspace } from "../operational/OperationalWorkspace";

const profileLabels = {
  first_name: "Nombre",
  last_name: "Apellido",
  document_type: "Tipo de documento",
  document_number: "Nro. de documento",
  birth_date: "Fecha de nacimiento",
  contact_email: "Correo electrónico",
  phone: "Teléfono",
  province: "Provincia",
  city: "Localidad",
} as const;
const documentTypes = ["DNI", "Pasaporte", "Cédula de identidad", "Otro"];
const provinces = [
  "Buenos Aires",
  "Catamarca",
  "Chaco",
  "Chubut",
  "CABA",
  "Córdoba",
  "Corrientes",
  "Entre Ríos",
  "Formosa",
  "Jujuy",
  "La Pampa",
  "La Rioja",
  "Mendoza",
  "Misiones",
  "Neuquén",
  "Río Negro",
  "Salta",
  "San Juan",
  "San Luis",
  "Santa Cruz",
  "Santa Fe",
  "Santiago del Estero",
  "Tierra del Fuego",
  "Tucumán",
  "Otro",
];
import type { Appointment, Availability, ClinicDetail, ClinicSummary } from "../types/appointments";

type AppointmentState =
  | { status: "idle" | "loading"; items: Appointment[]; error?: undefined }
  | { status: "success"; items: Appointment[]; error?: undefined }
  | { status: "error"; items: Appointment[]; error: string };

export function App() {
  const auth = useAuth();
  const { status: authStatus, userId: authUserId, getToken } = auth;
  const [clinics, setClinics] = useState<ClinicSummary[]>([]);
  const [clinic, setClinic] = useState<ClinicDetail>();
  const [slug, setSlug] = useState("");
  const [professional, setProfessional] = useState("");
  const [service, setService] = useState("");
  const [date, setDate] = useState(currentDate());
  const [availability, setAvailability] = useState<Availability>();
  const [appointmentState, setAppointmentState] = useState<AppointmentState>({
    status: "idle",
    items: [],
  });
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const [selectedSlot, setSelectedSlot] = useState<Availability["slots"][number]>();
  const [reservationPending, setReservationPending] = useState(false);
  const [loading, setLoading] = useState(true);
  const [platformReady, setPlatformReady] = useState(false);
  const clinicRequest = useRef(0);
  const catalogRequest = useRef(0);
  const availabilityRequest = useRef(0);
  const privateGeneration = useRef(0);
  const previousUser = useRef<string | undefined>(undefined);
  const privatePending = useRef(0);
  const reservationPendingRef = useRef(false);
  const [profile, setProfile] = useState<PatientProfileInput>();
  const [persistedProfile, setPersistedProfile] = useState<PatientProfileInput>();
  const [profileLoading, setProfileLoading] = useState(false);
  const [profileError, setProfileError] = useState("");
  const [profileMessage, setProfileMessage] = useState("");
  const [profileFieldErrors, setProfileFieldErrors] = useState<Record<string, string>>({});
  const [profileOpen, setProfileOpen] = useState(false);
  // This effect is the private-state boundary when authentication changes.
  useLayoutEffect(() => {
    bindAuth(auth);
    return () => bindAuth(undefined);
  }, [auth]);
  useEffect(() => {
    const userChanged = previousUser.current !== auth.userId;
    if (auth.status !== "authenticated" || userChanged) {
      privateGeneration.current += 1;
      setAppointmentState({ status: "idle", items: [] });
      setProfile(undefined);
      setPersistedProfile(undefined);
      setProfileOpen(false);
      setProfileError("");
      setProfileMessage("");
      setProfileFieldErrors({});
      setMessage("");
      setSelectedSlot(undefined);
      reservationPendingRef.current = false;
      setReservationPending(false);
      if (auth.status !== "authenticated") setError("");
    }
    previousUser.current = auth.userId;
  }, [auth.status, auth.userId]);
  useEffect(() => {
    if (authStatus !== "authenticated" || !authUserId) return;
    let active = true;
    setProfileLoading(true);
    Promise.resolve(getToken?.())
      .then((token) => (token ? getProfile() : undefined))
      .then((value) => {
        if (value && active) {
          const loaded = { ...value, user_id: undefined } as PatientProfileInput;
          setProfile(loaded);
          setPersistedProfile(loaded);
        }
      })
      .catch((cause) => {
        if (!active) return;
        if (cause instanceof ApiError && cause.status === 404) {
          const emptyProfile = {
            first_name: "",
            last_name: "",
            document_type: null,
            document_number: null,
            birth_date: null,
            contact_email: null,
            phone: null,
            province: null,
            city: null,
          };
          setProfile(emptyProfile);
          setPersistedProfile(emptyProfile);
        } else setProfileError(errorText(cause));
      })
      .finally(() => {
        if (active) setProfileLoading(false);
      });
    return () => {
      active = false;
    };
  }, [authStatus, authUserId, getToken]);
  useEffect(() => {
    if (authStatus !== "authenticated" || !authUserId) return;
    const generation = privateGeneration.current;
    void (getToken?.() ?? Promise.resolve(undefined))
      .then((token) => {
        if (token && generation === privateGeneration.current) void refreshAppointments();
        else if (
          !token &&
          generation === privateGeneration.current &&
          auth.status === "authenticated"
        )
          setAppointmentState({
            status: "error",
            items: [],
            error: "No se pudo preparar la sesión para consultar tus turnos.",
          });
      })
      .catch(() => {
        if (generation === privateGeneration.current && auth.status === "authenticated")
          setAppointmentState({
            status: "error",
            items: [],
            error: "No se pudo preparar la sesión para consultar tus turnos.",
          });
      });
  }, [authStatus, authUserId, getToken]); // eslint-disable-line react-hooks/exhaustive-deps
  async function submitProfile(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!profile) return;
    const errors: Record<string, string> = {};
    if (!profile.first_name.trim()) errors.first_name = "El nombre es obligatorio.";
    if (!profile.last_name.trim()) errors.last_name = "El apellido es obligatorio.";
    if (profile.document_type && !profile.document_number)
      errors.document_number = "Completá el número de documento.";
    if (profile.document_type === "DNI" && !/^\d{7,8}$/.test(profile.document_number ?? ""))
      errors.document_number = "El DNI debe tener 7 u 8 dígitos.";
    if (
      profile.document_type === "Pasaporte" &&
      !/^[A-Za-z0-9]{6,20}$/.test(profile.document_number ?? "")
    )
      errors.document_number = "El pasaporte debe tener entre 6 y 20 caracteres alfanuméricos.";
    if (profile.contact_email && !/^\S+@\S+\.\S+$/.test(profile.contact_email))
      errors.contact_email = "Ingresá un correo electrónico válido.";
    if (
      profile.phone &&
      (profile.phone.replace(/\D/g, "").length < 7 ||
        profile.phone.replace(/\D/g, "").length > 15 ||
        !/^[0-9+() .-]+$/.test(profile.phone))
    )
      errors.phone = "Ingresá un teléfono válido.";
    if (profile.birth_date && profile.birth_date > new Date().toISOString().slice(0, 10))
      errors.birth_date = "La fecha no puede ser futura.";
    if (profile.province && !provinces.includes(profile.province))
      errors.province = "Seleccioná una provincia válida.";
    if (profile.city && profile.city.length > 160) errors.city = "La localidad es demasiado larga.";
    setProfileFieldErrors(errors);
    setProfileError(Object.keys(errors).length ? "Revisá los campos marcados." : "");
    if (Object.keys(errors).length) return;
    try {
      const saved = await saveProfile(profile);
      const savedProfile = { ...saved, user_id: undefined } as PatientProfileInput;
      setProfile(savedProfile);
      setPersistedProfile(savedProfile);
      setProfileMessage("Perfil guardado.");
      setProfileError("");
    } catch (cause) {
      setProfileError(errorText(cause));
    }
  }
  useEffect(() => {
    let active = true;
    listClinics()
      .then((items) => {
        if (active) setClinics(items);
      })
      .catch((e) => {
        if (active) setError(errorText(e));
      })
      .finally(() => {
        if (active) setLoading(false);
        if (active) setPlatformReady(true);
      });
    return () => {
      active = false;
    };
  }, []);
  async function refreshPublicCatalog() {
    const request = ++catalogRequest.current;
    try {
      const items = await listClinics();
      if (request !== catalogRequest.current) return;
      setClinics(items);
      if (slug && !items.some((item) => item.slug === slug)) {
        clinicRequest.current += 1;
        availabilityRequest.current += 1;
        setSlug("");
        setClinic(undefined);
        setProfessional("");
        setService("");
        setAvailability(undefined);
        setSelectedSlot(undefined);
      }
    } catch (cause) {
      if (request === catalogRequest.current)
        setError("No se pudo actualizar el catálogo público.");
      throw cause;
    }
  }
  async function chooseClinic(value: string) {
    const request = ++clinicRequest.current;
    availabilityRequest.current += 1;
    setSlug(value);
    setClinic(undefined);
    setAvailability(undefined);
    setProfessional("");
    setService("");
    setError("");
    setMessage("");
    if (!value) return;
    try {
      const detail = await getClinic(value);
      if (request === clinicRequest.current) setClinic(detail);
    } catch (e) {
      if (request === clinicRequest.current) setError(errorText(e));
    }
  }
  async function refreshAvailability() {
    if (!slug || !professional || !service) return;
    const request = ++availabilityRequest.current;
    setAvailability(undefined);
    setError("");
    setMessage("");
    try {
      const result = await getAvailability(slug, professional, service, date);
      if (request === availabilityRequest.current) setAvailability(result);
    } catch (e) {
      if (request === availabilityRequest.current) setError(errorText(e));
    }
  }
  async function refreshAppointments() {
    if (auth.status !== "authenticated") return;
    const generation = privateGeneration.current;
    const pending = ++privatePending.current;
    setAppointmentState({ status: "loading", items: [] });
    setError("");
    setMessage("");
    try {
      const result = await listAppointments();
      if (
        generation === privateGeneration.current &&
        pending === privatePending.current &&
        auth.status === "authenticated"
      )
        setAppointmentState({ status: "success", items: result });
    } catch (e) {
      if (
        generation === privateGeneration.current &&
        pending === privatePending.current &&
        auth.status === "authenticated"
      )
        setAppointmentState({ status: "error", items: [], error: errorText(e) });
    }
  }
  function selectSlot(slot: Availability["slots"][number]) {
    if (auth.status !== "authenticated" || !clinic) {
      setError("Iniciá sesión para reservar.");
      return;
    }
    setSelectedSlot(slot);
    setError("");
    setMessage("");
  }
  function closeReservationDialog() {
    if (!reservationPendingRef.current) setSelectedSlot(undefined);
  }
  async function confirmReservation() {
    if (
      !selectedSlot ||
      auth.status !== "authenticated" ||
      !clinic ||
      reservationPendingRef.current
    )
      return;
    reservationPendingRef.current = true;
    setReservationPending(true);
    const generation = privateGeneration.current;
    setError("");
    setMessage("");
    try {
      await createAppointment({
        clinic_id: clinic.summary.id,
        professional_id: professional,
        service_id: service,
        starts_at: selectedSlot.starts_at,
      });
      if (generation !== privateGeneration.current || auth.status !== "authenticated") return;
      setSelectedSlot(undefined);
      setMessage("Reserva confirmada.");
      await refreshAvailability();
      if (generation === privateGeneration.current && auth.status === "authenticated")
        await refreshAppointments();
    } catch (e) {
      if (generation === privateGeneration.current) {
        setSelectedSlot(undefined);
        await refreshAvailability();
        if (auth.status === "authenticated") setError(errorText(e));
      }
    } finally {
      reservationPendingRef.current = false;
      setReservationPending(false);
    }
  }
  useEffect(() => {
    if (!selectedSlot) return;
    function onKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") closeReservationDialog();
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [selectedSlot]);
  const selectedProfessional = clinic?.professionals?.find((item) => item.id === professional);
  const selectedService = clinic?.services?.find((item) => item.id === service);
  return (
    <OperationalClinicProvider>
      <main className="app">
        <h1>BookFlow</h1>
        <PlatformAdministration ready={platformReady} onPublicationChanged={refreshPublicCatalog} />
        <section className="app-section profile-section">
          <h3>Mi perfil</h3>
          {auth.status !== "authenticated" ? (
            <p>Iniciá sesión para completar tu perfil.</p>
          ) : (
            <>
              <button
                type="button"
                onClick={() => {
                  setProfile(persistedProfile);
                  setProfileOpen(true);
                  setProfileFieldErrors({});
                  setProfileError("");
                  setProfileMessage("");
                }}
              >
                {persistedProfile ? "Editar perfil" : "Abrir perfil"}
              </button>
              {profileOpen &&
                (profileLoading ? (
                  <p role="status">Cargando perfil…</p>
                ) : profile ? (
                  <form onSubmit={submitProfile} className="profile-form">
                    <fieldset>
                      <legend>Datos personales</legend>
                      {(
                        [
                          "first_name",
                          "last_name",
                          "document_type",
                          "document_number",
                          "birth_date",
                        ] as const
                      ).map((field) => (
                        <ProfileField
                          key={field}
                          field={field}
                          profile={profile}
                          setProfile={setProfile}
                          error={profileFieldErrors[field]}
                        />
                      ))}
                    </fieldset>
                    <fieldset>
                      <legend>Datos de contacto</legend>
                      {(["contact_email", "phone"] as const).map((field) => (
                        <ProfileField
                          key={field}
                          field={field}
                          profile={profile}
                          setProfile={setProfile}
                          error={profileFieldErrors[field]}
                        />
                      ))}
                    </fieldset>
                    <fieldset>
                      <legend>Ubicación</legend>
                      {(["province", "city"] as const).map((field) => (
                        <ProfileField
                          key={field}
                          field={field}
                          profile={profile}
                          setProfile={setProfile}
                          error={profileFieldErrors[field]}
                        />
                      ))}
                    </fieldset>
                    <button type="submit">Guardar perfil</button>
                    <button
                      type="button"
                      onClick={() => {
                        setProfile(persistedProfile);
                        setProfileFieldErrors({});
                        setProfileError("");
                        setProfileMessage("");
                        setProfileOpen(false);
                      }}
                    >
                      Cancelar
                    </button>
                    {profileMessage && <p role="status">{profileMessage}</p>}
                    {profileError && <p role="alert">{profileError}</p>}
                  </form>
                ) : profileError ? (
                  <p role="alert">{profileError}</p>
                ) : null)}
            </>
          )}
        </section>
        <section className="app-section auth-section">
          {auth.status === "initializing" && <p>Iniciando sesión…</p>}
          {auth.status === "provisioning" && <p>Preparando tu cuenta…</p>}
          {auth.status === "error" && (
            <>
              <p role="alert">{auth.error}</p>
              <button onClick={() => void auth.retryProvision()}>
                Reintentar aprovisionamiento
              </button>
            </>
          )}
          {auth.status === "anonymous" ? (
            <>
              <button onClick={() => void auth.login()}>Ingresar</button>
              <button onClick={() => void auth.register()}>Registrarme</button>
            </>
          ) : (
            <button onClick={() => void auth.logout()}>Cerrar sesión</button>
          )}
        </section>
        <OperationalWorkspace onCatalogChanged={refreshPublicCatalog} />
        <section className="app-section catalog-section">
          <h2>Clínicas publicadas</h2>
          {loading ? (
            <p>Cargando…</p>
          ) : clinics.length === 0 ? (
            <p>No hay clínicas publicadas.</p>
          ) : (
            <select value={slug} onChange={(e) => chooseClinic(e.target.value)}>
              <option value="">Seleccionar clínica</option>
              {clinics.map((item) => (
                <option key={item.id} value={item.slug}>
                  {item.name}
                </option>
              ))}
            </select>
          )}
        </section>
        {clinic && (
          <section className="app-section clinic-section">
            <h2>{clinic.summary.name}</h2>
            <label>
              Profesional
              <select
                value={professional}
                onChange={(e) => {
                  setProfessional(e.target.value);
                  setService("");
                  availabilityRequest.current += 1;
                  setAvailability(undefined);
                  setError("");
                  setMessage("");
                }}
              >
                <option value="">Seleccionar</option>
                {clinic.professionals.map((item) => (
                  <option key={item.id} value={item.id}>
                    {item.display_name}
                  </option>
                ))}
              </select>
            </label>
            <label>
              Servicio
              <select
                value={service}
                onChange={(e) => {
                  setService(e.target.value);
                  availabilityRequest.current += 1;
                  setAvailability(undefined);
                  setError("");
                  setMessage("");
                }}
              >
                <option value="">Seleccionar</option>
                {clinic.services
                  .filter(
                    (item) =>
                      !professional ||
                      clinic.professionals
                        .find((p) => p.id === professional)
                        ?.service_ids.includes(item.id),
                  )
                  .map((item) => (
                    <option key={item.id} value={item.id}>
                      {item.name}
                    </option>
                  ))}
              </select>
            </label>
            <label>
              Fecha ({timeZoneLabel(browserTimeZone())})
              <input
                type="date"
                value={date}
                min={currentDate()}
                onChange={(e) => {
                  setDate(e.target.value);
                  availabilityRequest.current += 1;
                  setAvailability(undefined);
                  setError("");
                  setMessage("");
                }}
              />
            </label>
            <button onClick={refreshAvailability}>Consultar disponibilidad</button>
            {availability && (
              <div>
                <h3>Horarios</h3>
                {availability.slots.length === 0 ? (
                  <p>No hay horarios disponibles.</p>
                ) : (
                  availability.slots.map((slot) => (
                    <button key={slot.starts_at} onClick={() => selectSlot(slot)}>
                      {formatTime(slot.starts_at, browserTimeZone())} — Reservar
                    </button>
                  ))
                )}
              </div>
            )}
          </section>
        )}
        <section className="app-section appointments-section">
          <h2>Mis turnos</h2>
          <button onClick={refreshAppointments} disabled={auth.status !== "authenticated"}>
            Actualizar turnos
          </button>
          {auth.status !== "authenticated" ? (
            <p>Iniciá sesión para consultar tus turnos.</p>
          ) : appointmentState.status === "loading" ? (
            <p role="status">Cargando turnos…</p>
          ) : appointmentState.status === "error" ? (
            <>
              <p role="alert">{appointmentState.error}</p>
              <button type="button" onClick={() => void refreshAppointments()}>
                Reintentar turnos
              </button>
            </>
          ) : appointmentState.status === "idle" ? (
            <p role="status">Preparando la consulta de turnos…</p>
          ) : appointmentState.items.length === 0 ? (
            <p>No hay turnos para mostrar.</p>
          ) : (
            <ul>
              {appointmentState.items.map((item) => (
                <li key={item.id}>
                  {formatDateTime(item.starts_at, browserTimeZone())} —{" "}
                  {translateStatus(item.status)} (Zona local: {browserTimeZone()})
                </li>
              ))}
            </ul>
          )}
        </section>
        {message && <p role="status">{message}</p>}
        {error && <p role="alert">{error}</p>}
        {selectedSlot && clinic && selectedProfessional && selectedService && (
          <div className="modal-backdrop" role="presentation">
            <section
              className="modal"
              role="dialog"
              aria-modal="true"
              aria-labelledby="reservation-dialog-title"
            >
              <h2 id="reservation-dialog-title">Confirmar reserva</h2>
              <dl>
                <dt>Clínica</dt>
                <dd>{clinic.summary.name}</dd>
                <dt>Profesional</dt>
                <dd>{selectedProfessional.display_name}</dd>
                <dt>Servicio</dt>
                <dd>{selectedService.name}</dd>
                <dt>Fecha</dt>
                <dd>{formatDate(selectedSlot.starts_at, browserTimeZone())}</dd>
                <dt>Horario</dt>
                <dd>
                  {formatTime(selectedSlot.starts_at, browserTimeZone())} —{" "}
                  {formatTime(selectedSlot.ends_at, browserTimeZone())}
                </dd>
                <dt>Duración</dt>
                <dd>{availability?.duration_minutes} minutos</dd>
                <dt>Zona horaria</dt>
                <dd>
                  Zona local del navegador: {browserTimeZone()} (clínica: {clinic.summary.timezone})
                </dd>
              </dl>
              <div className="modal-actions">
                <button onClick={closeReservationDialog} disabled={reservationPending}>
                  Cancelar
                </button>
                <button onClick={() => void confirmReservation()} disabled={reservationPending}>
                  {reservationPending ? "Confirmando…" : "Confirmar reserva"}
                </button>
              </div>
            </section>
          </div>
        )}
      </main>
    </OperationalClinicProvider>
  );
}

function ProfileField({
  field,
  profile,
  setProfile,
  error,
}: {
  field: keyof PatientProfileInput;
  profile: PatientProfileInput;
  setProfile: (value: PatientProfileInput) => void;
  error?: string;
}) {
  const id = `profile-${field}`;
  const value = profile[field] ?? "";
  const common = {
    id,
    value,
    "aria-invalid": Boolean(error),
    "aria-describedby": error ? `${id}-error` : undefined,
    onChange: (event: React.ChangeEvent<HTMLInputElement | HTMLSelectElement>) =>
      setProfile({ ...profile, [field]: event.target.value || null }),
  };
  return (
    <label htmlFor={id}>
      {profileLabels[field]}
      {["first_name", "last_name"].includes(field) && (
        <span className="required"> (obligatorio)</span>
      )}
      {field === "document_type" ? (
        <select {...common}>
          <option value="">Sin especificar</option>
          {documentTypes.map((item) => (
            <option key={item} value={item}>
              {item}
            </option>
          ))}
        </select>
      ) : field === "province" ? (
        <select {...common}>
          <option value="">Sin especificar</option>
          {provinces.map((item) => (
            <option key={item} value={item}>
              {item}
            </option>
          ))}
        </select>
      ) : (
        <input
          {...common}
          type={
            field === "birth_date"
              ? "date"
              : field === "contact_email"
                ? "email"
                : field === "phone"
                  ? "tel"
                  : "text"
          }
        />
      )}
      {error && (
        <span id={`${id}-error`} className="field-error">
          {error}
        </span>
      )}
    </label>
  );
}
function errorText(error: unknown): string {
  if (!(error instanceof ApiError)) return "No se pudo completar la operación.";
  if (error.code === "appointment_in_past")
    return "Ese horario ya pasó. Actualizá la disponibilidad y elegí un horario futuro.";
  return `${error.code}: ${error.message}`;
}
function currentDate(): string {
  const now = new Date();
  const offset = now.getTimezoneOffset() * 60000;
  return new Date(now.getTime() - offset).toISOString().slice(0, 10);
}

export function formatDate(instant: string, timeZone: string): string {
  return new Intl.DateTimeFormat("es-AR", { dateStyle: "short", timeZone }).format(
    new Date(instant),
  );
}

export function formatTime(instant: string, timeZone: string): string {
  return new Intl.DateTimeFormat("es-AR", {
    hour: "2-digit",
    minute: "2-digit",
    timeZone,
    hour12: false,
  }).format(new Date(instant));
}

export function formatDateTime(instant: string, timeZone: string): string {
  return `${formatDate(instant, timeZone)} ${formatTime(instant, timeZone)}`;
}

export function browserTimeZone(): string {
  return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
}

export function timeZoneLabel(timeZone: string, instant = new Date().toISOString()): string {
  const parts = new Intl.DateTimeFormat("es-AR", {
    timeZone,
    timeZoneName: "longOffset",
  }).formatToParts(new Date(instant));
  const offset = parts.find((part) => part.type === "timeZoneName")?.value ?? "UTC";
  return ["America/Buenos_Aires", "America/Argentina/Buenos_Aires"].includes(timeZone)
    ? "Hora argentina (UTC−3)"
    : `${timeZone} (${offset})`;
}

export function translateStatus(status: string): string {
  return (
    { confirmed: "confirmado", completed: "completado", cancelled: "cancelado" }[status] ?? status
  );
}
