import { useEffect, useRef, useState } from "react";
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
  const [token, setToken] = useState("");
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
    if (!token) return;
    setError("");
    setMessage("");
    try {
      setAppointments(await listAppointments(token));
    } catch (e) {
      setError(errorText(e));
    }
  }
  async function reserve(starts_at: string) {
    if (!token || !clinic) {
      setError("Ingresá un JWT para reservar.");
      return;
    }
    setError("");
    setMessage("");
    try {
      await createAppointment(
        {
          clinic_id: clinic.summary.id,
          professional_id: professional,
          service_id: service,
          starts_at,
        },
        token,
      );
      setMessage("Reserva confirmada.");
      await refreshAvailability();
      await refreshAppointments();
    } catch (e) {
      setError(errorText(e));
    }
  }
  return (
    <main className="app">
      <h1>BookFlow</h1>
      <label>
        JWT de demostración (solo memoria)
        <input type="password" value={token} onChange={(e) => setToken(e.target.value)} />
      </label>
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
        <button onClick={refreshAppointments} disabled={!token}>
          Actualizar turnos
        </button>
        {appointments.length === 0 ? (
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
