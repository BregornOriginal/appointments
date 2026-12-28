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
  listClinicsPage,
  getProfile,
  saveProfile,
} from "../api/client";
import type { PatientProfileInput } from "../types/profile";
import { loadGeographicCatalog } from "../georef/catalog";
import type { GeographicCatalog } from "../georef/catalog";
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
import type {
  Appointment,
  Availability,
  ClinicDetail,
  ClinicSummary,
  PublicClinicQuery,
} from "../types/appointments";

type AppointmentState =
  | { status: "idle" | "loading"; items: Appointment[]; error?: undefined }
  | { status: "success"; items: Appointment[]; error?: undefined }
  | { status: "error"; items: Appointment[]; error: string };

type DirectoryFilters = {
  name: string;
  province: string;
  locality: string;
};

const emptyDirectoryFilters: DirectoryFilters = { name: "", province: "", locality: "" };
const directoryPageSize = 20;

export function App() {
  const auth = useAuth();
  const { status: authStatus, userId: authUserId, getToken } = auth;
  const [clinics, setClinics] = useState<ClinicSummary[]>([]);
  const [draftFilters, setDraftFilters] = useState<DirectoryFilters>(emptyDirectoryFilters);
  const [appliedFilters, setAppliedFilters] = useState<DirectoryFilters>(emptyDirectoryFilters);
  const [geographicCatalog, setGeographicCatalog] = useState<GeographicCatalog>();
  const [geographicLoading, setGeographicLoading] = useState(true);
  const [geographicError, setGeographicError] = useState("");
  const [nextCursor, setNextCursor] = useState<string | null>(null);
  const [paginationLoading, setPaginationLoading] = useState(false);
  const [paginationError, setPaginationError] = useState("");
  const [directoryError, setDirectoryError] = useState("");
  const [paginationStopped, setPaginationStopped] = useState(false);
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
  const seenCursors = useRef<Set<string>>(new Set());
  const paginationPendingRef = useRef(false);
  const deferredCatalogRefreshRef = useRef(false);
  const availabilityRequest = useRef(0);
  const privateGeneration = useRef(0);
  const previousUser = useRef<string | undefined>(undefined);
  const privatePending = useRef(0);
  const reservationPendingRef = useRef(false);
  const sessionGeneration = useRef(0);
  const sessionActive = useRef(false);
  const [profile, setProfile] = useState<PatientProfileInput>();
  const [persistedProfile, setPersistedProfile] = useState<PatientProfileInput>();
  const [profileLoading, setProfileLoading] = useState(false);
  const [profileError, setProfileError] = useState("");
  const [profileMessage, setProfileMessage] = useState("");
  const [profileFieldErrors, setProfileFieldErrors] = useState<Record<string, string>>({});
  const [profileOpen, setProfileOpen] = useState(false);
  const [patientView, setPatientView] = useState<"booking" | "appointments">("booking");
  // This effect is the private-state boundary when authentication changes.
  useLayoutEffect(() => {
    bindAuth(auth);
    return () => bindAuth(undefined);
  }, [auth]);
  useEffect(() => {
    sessionGeneration.current += 1;
    sessionActive.current = auth.status === "authenticated";
    const userChanged = previousUser.current !== auth.userId;
    if (auth.status !== "authenticated" || userChanged) {
      setPatientView("booking");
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
  function resetDirectorySelection() {
    clinicRequest.current += 1;
    availabilityRequest.current += 1;
    setSlug("");
    setClinic(undefined);
    setProfessional("");
    setService("");
    setAvailability(undefined);
    setSelectedSlot(undefined);
  }
  function validGeographicFilters(filters: DirectoryFilters): boolean {
    if (!filters.locality) return true;
    if (!filters.province || !geographicCatalog) return false;
    return geographicCatalog.localities.some(
      (locality) => locality.id === filters.locality && locality.province_id === filters.province,
    );
  }
  function queryForFilters(filters: DirectoryFilters, cursor?: string): PublicClinicQuery {
    return {
      name: filters.name.trim(),
      province: filters.province,
      locality: filters.locality,
      limit: directoryPageSize,
      ...(cursor ? { cursor } : {}),
    };
  }
  async function requestDirectoryPage(
    filters: DirectoryFilters,
    generation: number,
    cursor?: string,
  ) {
    const isPagination = Boolean(cursor);
    if (isPagination && paginationPendingRef.current) return;
    if (isPagination && (!cursor || seenCursors.current.has(cursor))) {
      if (generation !== catalogRequest.current) return;
      setPaginationStopped(true);
      setPaginationError("La paginación recibió un cursor repetido o cíclico.");
      return;
    }
    if (isPagination) {
      paginationPendingRef.current = true;
      setPaginationLoading(true);
    }
    try {
      const page = await listClinicsPage(queryForFilters(filters, cursor));
      if (generation !== catalogRequest.current) return;
      const pageItems = Array.isArray(page.items) ? page.items : [];
      const pageCursor = typeof page.next_cursor === "string" ? page.next_cursor : null;
      const pageHistory = new Set(seenCursors.current);
      if (cursor) pageHistory.add(cursor);
      if (cursor && pageCursor && pageHistory.has(pageCursor)) {
        setPaginationStopped(true);
        setPaginationError("La paginación recibió un cursor repetido o cíclico.");
        return;
      }
      if (cursor) {
        seenCursors.current.add(cursor);
        setClinics((current) => [...current, ...pageItems]);
      } else {
        setClinics(pageItems);
      }
      setNextCursor(pageCursor);
      setPaginationError("");
      setPaginationStopped(false);
      setLoading(false);
    } catch (cause) {
      if (generation !== catalogRequest.current) return;
      if (isPagination) setPaginationError(errorText(cause));
      else {
        setClinics([]);
        setDirectoryError(errorText(cause));
        setLoading(false);
      }
    } finally {
      if (generation === catalogRequest.current && isPagination) {
        paginationPendingRef.current = false;
        setPaginationLoading(false);
      }
      if (generation === catalogRequest.current && !isPagination) {
        setPlatformReady(true);
      }
    }
  }
  async function startDirectorySearch(filters: DirectoryFilters) {
    if (!sessionActive.current) return;
    const session = sessionGeneration.current;
    const normalized = { ...filters, name: filters.name.trim() };
    if (!validGeographicFilters(normalized)) {
      setError("Seleccioná una localidad válida para la provincia elegida.");
      return;
    }
    const generation = ++catalogRequest.current;
    paginationPendingRef.current = false;
    setPaginationLoading(false);
    seenCursors.current = new Set();
    setAppliedFilters(normalized);
    setClinics([]);
    setNextCursor(null);
    setPaginationError("");
    setPaginationStopped(false);
    setDirectoryError("");
    setLoading(true);
    setError("");
    resetDirectorySelection();
    await requestDirectoryPage(normalized, generation);
    if (session !== sessionGeneration.current) return;
  }
  async function refreshPublicCatalog() {
    if (!sessionActive.current) return;
    if (reservationPendingRef.current) {
      deferredCatalogRefreshRef.current = true;
      return;
    }
    await startDirectorySearch(appliedFilters);
  }
  function submitDirectorySearch(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (reservationPendingRef.current) return;
    void startDirectorySearch(draftFilters);
  }
  function clearDirectorySearch() {
    if (reservationPendingRef.current) return;
    setDraftFilters(emptyDirectoryFilters);
    void startDirectorySearch(emptyDirectoryFilters);
  }
  function loadMoreClinics() {
    if (!sessionActive.current) return;
    if (
      reservationPendingRef.current ||
      paginationPendingRef.current ||
      !nextCursor ||
      paginationStopped
    )
      return;
    void requestDirectoryPage(appliedFilters, catalogRequest.current, nextCursor);
  }
  function retryDirectorySearch() {
    if (!sessionActive.current || reservationPendingRef.current) return;
    void startDirectorySearch(appliedFilters);
  }
  useEffect(() => {
    if (authStatus !== "authenticated") {
      catalogRequest.current += 1;
      setClinics([]);
      setDirectoryError("");
      setDraftFilters(emptyDirectoryFilters);
      setAppliedFilters(emptyDirectoryFilters);
      setNextCursor(null);
      setPaginationError("");
      setPaginationStopped(false);
      setClinic(undefined);
      setSlug("");
      setProfessional("");
      setService("");
      setAvailability(undefined);
      setSelectedSlot(undefined);
      clinicRequest.current += 1;
      availabilityRequest.current += 1;
      reservationPendingRef.current = false;
      deferredCatalogRefreshRef.current = false;
      setPlatformReady(false);
      setGeographicLoading(true);
      return;
    }
    let active = true;
    const session = sessionGeneration.current;
    void startDirectorySearch(emptyDirectoryFilters).then(() => {
      if (!active || session !== sessionGeneration.current || !sessionActive.current) return;
      return loadGeographicCatalog()
        .then((catalog) => {
          if (active && session === sessionGeneration.current && sessionActive.current) {
            setGeographicCatalog(catalog);
            setGeographicError("");
          }
        })
        .catch((cause) => {
          if (active && session === sessionGeneration.current && sessionActive.current)
            setGeographicError(errorText(cause));
        })
        .finally(() => {
          if (active && session === sessionGeneration.current) setGeographicLoading(false);
        });
    });
    return () => {
      active = false;
      catalogRequest.current += 1;
    };
  }, [authStatus]); // eslint-disable-line react-hooks/exhaustive-deps
  async function chooseClinic(value: string) {
    if (!sessionActive.current || reservationPendingRef.current || value === slug) return;
    const request = ++clinicRequest.current;
    availabilityRequest.current += 1;
    setSlug(value);
    setClinic(undefined);
    setAvailability(undefined);
    setSelectedSlot(undefined);
    setProfessional("");
    setService("");
    setError("");
    setMessage("");
    if (!value) return;
    try {
      const detail = await getClinic(value);
      if (request === clinicRequest.current && sessionActive.current) setClinic(detail);
    } catch (e) {
      if (request === clinicRequest.current && sessionActive.current) setError(errorText(e));
    }
  }
  async function refreshAvailability() {
    if (!sessionActive.current || !slug || !professional || !service) return;
    const request = ++availabilityRequest.current;
    setAvailability(undefined);
    setError("");
    setMessage("");
    try {
      const result = await getAvailability(slug, professional, service, date);
      if (request === availabilityRequest.current && sessionActive.current) setAvailability(result);
    } catch (e) {
      if (request === availabilityRequest.current && sessionActive.current) setError(errorText(e));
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
    const session = sessionGeneration.current;
    setError("");
    setMessage("");
    try {
      await createAppointment({
        clinic_id: clinic.summary.id,
        professional_id: professional,
        service_id: service,
        starts_at: selectedSlot.starts_at,
      });
      if (
        generation !== privateGeneration.current ||
        session !== sessionGeneration.current ||
        !sessionActive.current
      )
        return;
      setSelectedSlot(undefined);
      setMessage("Reserva confirmada.");
      await refreshAvailability();
      if (
        generation === privateGeneration.current &&
        session === sessionGeneration.current &&
        sessionActive.current
      )
        await refreshAppointments();
    } catch (e) {
      if (generation === privateGeneration.current && session === sessionGeneration.current) {
        setSelectedSlot(undefined);
        await refreshAvailability();
        if (sessionActive.current) setError(errorText(e));
      }
    } finally {
      const currentGeneration =
        generation === privateGeneration.current &&
        session === sessionGeneration.current &&
        sessionActive.current;
      if (!currentGeneration) {
        if (
          session === sessionGeneration.current &&
          sessionActive.current &&
          deferredCatalogRefreshRef.current &&
          !reservationPendingRef.current
        ) {
          deferredCatalogRefreshRef.current = false;
          void refreshPublicCatalog();
        }
      } else {
        reservationPendingRef.current = false;
        setReservationPending(false);
        if (deferredCatalogRefreshRef.current) {
          deferredCatalogRefreshRef.current = false;
          void refreshPublicCatalog();
        }
      }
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
      <main className={`app${auth.status === "anonymous" ? " unauthenticated-landing" : ""}`}>
        {auth.status === "authenticated" ? (
          <header className="bookflow-header">
            <div className="bookflow-brand">
              <h1>BookFlow</h1>
            </div>
            <div className="header-actions">
              <button
                type="button"
                onClick={() => {
                  if (!profileOpen) {
                    if (!profile) setProfile(persistedProfile);
                    setProfileOpen(true);
                    setProfileFieldErrors({});
                    setProfileError("");
                    setProfileMessage("");
                  }
                }}
              >
                Mi perfil
              </button>
              <button type="button" onClick={() => void auth.logout()}>
                Cerrar sesión
              </button>
            </div>
            <nav className="patient-header-nav" aria-label="Navegación del paciente">
              <button
                type="button"
                className={patientView === "booking" ? "active" : undefined}
                aria-current={patientView === "booking" ? "page" : undefined}
                onClick={() => {
                  setProfileOpen(false);
                  setPatientView("booking");
                }}
              >
                Buscar turnos
              </button>
              <button
                type="button"
                className={patientView === "appointments" ? "active" : undefined}
                aria-current={patientView === "appointments" ? "page" : undefined}
                onClick={() => {
                  setProfileOpen(false);
                  setPatientView("appointments");
                }}
              >
                Mis turnos
              </button>
            </nav>
          </header>
        ) : (
          <h1>BookFlow</h1>
        )}
        {auth.status === "authenticated" && (
          <PlatformAdministration
            ready={platformReady}
            onPublicationChanged={refreshPublicCatalog}
          />
        )}
        {auth.status === "authenticated" && profileOpen && (
          <section className="app-section profile-section">
            <h3 className="sr-only">Mi perfil</h3>
            {auth.status === "authenticated" && (
              <>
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
        )}
        {auth.status !== "authenticated" && (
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
                <button onClick={() => void auth.register()}>Registrar paciente</button>
              </>
            ) : (
              <button onClick={() => void auth.logout()}>Cerrar sesión</button>
            )}
          </section>
        )}
        {auth.status === "authenticated" && (
          <>
            <OperationalWorkspace onCatalogChanged={refreshPublicCatalog} />
            {patientView === "booking" && (
              <section className="app-section directory-filters-section">
                <h2>Encontrá tu próximo turno</h2>
                <p>Buscá una clínica y consultá sus horarios disponibles.</p>
                <h3>Buscar clínicas</h3>
                <form onSubmit={submitDirectorySearch}>
                  <div className="directory-field">
                    <label htmlFor="directory-name">Nombre de la clínica</label>
                    <input
                      id="directory-name"
                      value={draftFilters.name}
                      onChange={(event) =>
                        setDraftFilters((current) => ({ ...current, name: event.target.value }))
                      }
                    />
                  </div>
                  <div className="directory-field">
                    <label htmlFor="directory-province">Provincia</label>
                    <select
                      id="directory-province"
                      value={draftFilters.province}
                      onChange={(event) =>
                        setDraftFilters((current) => ({
                          ...current,
                          province: event.target.value,
                          locality: "",
                        }))
                      }
                      disabled={geographicLoading}
                    >
                      <option value="">Todas las provincias</option>
                      {geographicCatalog?.provinces.map((province) => (
                        <option key={province.id} value={province.id}>
                          {province.name}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div className="directory-field">
                    <label htmlFor="directory-locality">Localidad</label>
                    <select
                      id="directory-locality"
                      value={draftFilters.locality}
                      onChange={(event) =>
                        setDraftFilters((current) => ({ ...current, locality: event.target.value }))
                      }
                      disabled={!draftFilters.province || geographicLoading}
                    >
                      <option value="">Todas las localidades</option>
                      {geographicCatalog?.localities
                        .filter((locality) => locality.province_id === draftFilters.province)
                        .map((locality) => (
                          <option key={locality.id} value={locality.id}>
                            {locality.name}
                          </option>
                        ))}
                    </select>
                  </div>
                  {geographicLoading && <p role="status">Cargando ubicaciones…</p>}
                  {geographicError && (
                    <p role="alert">No se pudieron cargar las ubicaciones: {geographicError}</p>
                  )}
                  <div className="directory-actions">
                    <button type="submit" className="primary-button" disabled={reservationPending}>
                      Buscar clínicas
                    </button>
                    <button
                      type="button"
                      onClick={clearDirectorySearch}
                      disabled={reservationPending}
                    >
                      Limpiar
                    </button>
                  </div>
                </form>
              </section>
            )}
            {patientView === "booking" && (
              <section className="app-section catalog-section">
                <h2>Clínicas disponibles</h2>
                {loading ? (
                  <p role="status">Cargando clínicas…</p>
                ) : directoryError && clinics.length === 0 ? (
                  <>
                    <p role="alert">No se pudieron cargar las clínicas: {directoryError}</p>
                    <button
                      type="button"
                      className="primary-button"
                      onClick={retryDirectorySearch}
                      disabled={reservationPending}
                    >
                      Reintentar búsqueda
                    </button>
                  </>
                ) : clinics.length === 0 ? (
                  <p role="status">No hay clínicas disponibles.</p>
                ) : (
                  <>
                    <p className="catalog-count" role="status">
                      {clinics.length}{" "}
                      {clinics.length === 1 ? "clínica mostrada" : "clínicas mostradas"}
                      <span className="catalog-order">Orden alfabético</span>
                    </p>
                    <div
                      className="clinic-card-list"
                      aria-label="Resultados de clínicas publicadas"
                    >
                      {clinics.map((item) => {
                        const selected = item.slug === slug;
                        return (
                          <article
                            className={`clinic-card${selected ? " selected" : ""}`}
                            key={item.id}
                          >
                            <div className="clinic-card-content">
                              <h3>{item.name}</h3>
                              {(item.province || item.locality) && (
                                <p className="clinic-card-location">
                                  {[item.locality, item.province].filter(Boolean).join(", ")}
                                </p>
                              )}
                              {item.short_description && <p>{item.short_description}</p>}
                            </div>
                            <button
                              type="button"
                              className={selected ? "primary-button" : "directory-primary-button"}
                              aria-label={`${
                                selected ? "Clínica seleccionada" : "Ver disponibilidad"
                              }: ${item.name}`}
                              aria-pressed={selected}
                              disabled={reservationPending}
                              onClick={() => void chooseClinic(item.slug)}
                            >
                              {selected ? "Clínica seleccionada" : "Ver disponibilidad"}
                              {!selected && <span className="sr-only"> Seleccionar clínica</span>}
                            </button>
                          </article>
                        );
                      })}
                    </div>
                  </>
                )}
                {paginationError && <p role="alert">{paginationError}</p>}
                {paginationStopped ? (
                  <p role="status">La paginación se detuvo por integridad del cursor.</p>
                ) : nextCursor ? (
                  <button
                    type="button"
                    onClick={loadMoreClinics}
                    disabled={paginationLoading || reservationPending || paginationStopped}
                  >
                    {paginationLoading
                      ? "Cargando más…"
                      : paginationError
                        ? "Reintentar carga"
                        : "Cargar más clínicas"}
                  </button>
                ) : (
                  !loading &&
                  !directoryError && <p role="status">No hay más clínicas para cargar.</p>
                )}
              </section>
            )}
            {patientView === "booking" && clinic && (
              <section className="app-section clinic-section">
                <h2>{clinic.summary.name}</h2>
                {clinic.profile && (
                  <section className="clinic-public-profile" aria-labelledby="clinic-profile-title">
                    <h3 id="clinic-profile-title">Información pública</h3>
                    {clinic.profile.short_description && <p>{clinic.profile.short_description}</p>}
                    {(clinic.profile.address_line ||
                      clinic.profile.locality ||
                      clinic.profile.province) && (
                      <p>
                        {[
                          clinic.profile.address_line,
                          clinic.profile.locality,
                          clinic.profile.province,
                        ]
                          .filter(Boolean)
                          .join(", ")}
                      </p>
                    )}
                    {clinic.profile.postal_code && (
                      <p>Código postal: {clinic.profile.postal_code}</p>
                    )}
                    {clinic.profile.website_url && (
                      <p>
                        <a href={clinic.profile.website_url}>Sitio web de la clínica</a>
                      </p>
                    )}
                  </section>
                )}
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
            {patientView === "appointments" && (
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
            )}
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
                      Zona local del navegador: {browserTimeZone()} (clínica:{" "}
                      {clinic.summary.timezone})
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
          </>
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
