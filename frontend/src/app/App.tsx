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
  const [loading, setLoading] = useState(true);
  const clinicRequest = useRef(0);
  const availabilityRequest = useRef(0);
  const privateGeneration = useRef(0);
  const previousUser = useRef<string | undefined>(undefined);
  const privatePending = useRef(0);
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
      setError(errorText(e));
    }
  }
  async function reserve(starts_at: string) {
    if (auth.status !== "authenticated" || !clinic) {
      setError("Iniciá sesión para reservar.");
      return;
    }
    setError("");
    setMessage("");
    const generation = privateGeneration.current;
    try {
      await createAppointment({
        clinic_id: clinic.summary.id,
        professional_id: professional,
        service_id: service,
        starts_at,
      });
      if (generation !== privateGeneration.current || auth.status !== "authenticated") return;
      setMessage("Reserva confirmada.");
      await refreshAvailability();
      if (generation === privateGeneration.current && auth.status === "authenticated")
        await refreshAppointments();
    } catch (e) {
      setError(errorText(e));
    }
  }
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
                  <button key={slot.starts_at} onClick={() => reserve(slot.starts_at)}>
                    {new Date(slot.starts_at).toLocaleTimeString()} — Reservar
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
                {new Date(item.starts_at).toLocaleString()} — {item.status}
              </li>
            ))}
          </ul>
        )}
      </section>
      {message && <p role="status">{message}</p>}
      {error && <p role="alert">{error}</p>}
    </main>
  );
}
function errorText(error: unknown): string {
  return error instanceof ApiError
    ? `${error.code}: ${error.message}`
    : "No se pudo completar la operación.";
}
function currentDate(): string {
  const now = new Date();
  const offset = now.getTimezoneOffset() * 60000;
  return new Date(now.getTime() - offset).toISOString().slice(0, 10);
}
