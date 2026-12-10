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
} from "../api/client";
import type { Appointment, Availability, ClinicDetail, ClinicSummary } from "../types/appointments";

export function App() {
  const auth = useAuth();
  const [clinics, setClinics] = useState<ClinicSummary[]>([]);
  const [clinic, setClinic] = useState<ClinicDetail>();
  const [slug, setSlug] = useState("");
  const [professional, setProfessional] = useState("");
  const [service, setService] = useState("");
  const [date, setDate] = useState(currentDate());
  const [availability, setAvailability] = useState<Availability>();
  const [appointments, setAppointments] = useState<Appointment[]>([]);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const [selectedSlot, setSelectedSlot] = useState<Availability["slots"][number]>();
  const [reservationPending, setReservationPending] = useState(false);
  const [loading, setLoading] = useState(true);
  const clinicRequest = useRef(0);
  const availabilityRequest = useRef(0);
  const privateGeneration = useRef(0);
  const previousUser = useRef<string | undefined>(undefined);
  const privatePending = useRef(0);
  const reservationPendingRef = useRef(false);
  // This effect is the private-state boundary when authentication changes.
  useLayoutEffect(() => {
    bindAuth(auth);
    return () => bindAuth(undefined);
  }, [auth]);
  useEffect(() => {
    const userChanged = previousUser.current !== auth.userId;
    if (auth.status !== "authenticated" || userChanged) {
      privateGeneration.current += 1;
      setAppointments([]);
      setMessage("");
      setSelectedSlot(undefined);
      reservationPendingRef.current = false;
      setReservationPending(false);
      if (auth.status !== "authenticated") setError("");
    }
    previousUser.current = auth.userId;
  }, [auth.status, auth.userId]);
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
      });
    return () => {
      active = false;
    };
  }, []);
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
    setError("");
    setMessage("");
    try {
      const result = await listAppointments();
      if (
        generation === privateGeneration.current &&
        pending === privatePending.current &&
        auth.status === "authenticated"
      )
        setAppointments(result);
    } catch (e) {
      if (generation === privateGeneration.current && auth.status === "authenticated")
        setError(errorText(e));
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
  const selectedProfessional = clinic?.professionals.find((item) => item.id === professional);
  const selectedService = clinic?.services.find((item) => item.id === service);
  return (
    <main className="app">
      <h1>BookFlow</h1>
      <section>
        {auth.status === "initializing" && <p>Iniciando sesión…</p>}
        {auth.status === "provisioning" && <p>Preparando tu cuenta…</p>}
        {auth.status === "error" && (
          <>
            <p role="alert">{auth.error}</p>
            <button onClick={() => void auth.retryProvision()}>Reintentar aprovisionamiento</button>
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
      <section>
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
        <section>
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
            Fecha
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
                    {formatTime(slot.starts_at, availability.timezone)} — Reservar
                  </button>
                ))
              )}
            </div>
          )}
        </section>
      )}
      <section>
        <h2>Mis turnos</h2>
        <button onClick={refreshAppointments} disabled={auth.status !== "authenticated"}>
          Actualizar turnos
        </button>
        {auth.status !== "authenticated" ? (
          <p>Iniciá sesión para consultar tus turnos.</p>
        ) : appointments.length === 0 ? (
          <p>No hay turnos para mostrar.</p>
        ) : (
          <ul>
            {appointments.map((item) => (
              <li key={item.id}>
                {formatDateTime(item.starts_at, clinic?.summary.timezone ?? "UTC")} — {item.status}{" "}
                ({clinic?.summary.timezone ?? "UTC"})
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
              <dd>{formatDate(selectedSlot.starts_at, clinic.summary.timezone)}</dd>
              <dt>Horario</dt>
              <dd>
                {formatTime(selectedSlot.starts_at, clinic.summary.timezone)} —{" "}
                {formatTime(selectedSlot.ends_at, clinic.summary.timezone)}
              </dd>
              <dt>Duración</dt>
              <dd>{availability?.duration_minutes} minutos</dd>
              <dt>Zona horaria</dt>
              <dd>{clinic.summary.timezone}</dd>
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
