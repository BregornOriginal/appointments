import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { Link, Navigate } from "react-router";
import { ClinicSchedulingPanel } from "../components/ClinicSchedulingPanel";
import { useAuth } from "../context/AuthContext";
import { DEFAULT_LOCALE, getDictionary } from "../i18n";
import {
  createInstitutionalClinic,
  createOrganization,
  createOrganizationInvitation,
  createProfessional,
  createService,
  getInstitutionalClinic,
  listMyOrganizations,
  listOrganizationInvitations,
  listOrganizationMemberships,
  listProfessionals,
  listServices,
  publishClinic,
  revokeOrganizationInvitation,
  revokeOrganizationMembership,
  submitOrganizationForReview,
  unpublishClinic,
  updateInstitutionalClinic,
  updateOrganization,
  updateProfessional,
  updateProfessionalServices,
  updateService
} from "../lib/api";
import { ApiClientError } from "../lib/apiClient";
import type {
  ConfirmationMode,
  InstitutionalClinic,
  InstitutionalProfessional,
  InstitutionalService,
  OrganizationInvitationItem,
  OrganizationItem,
  OrganizationMembershipItem
} from "../types/api";

type Tab = "organization" | "team" | "clinic" | "catalog" | "scheduling";

export function InstitutionalPortalPage() {
  const t = getDictionary(DEFAULT_LOCALE);
  const { user, loading } = useAuth();

  const [orgs, setOrgs] = useState<OrganizationItem[]>([]);
  const [selectedOrgId, setSelectedOrgId] = useState<string>("");
  const [orgsLoading, setOrgsLoading] = useState(true);
  const [tab, setTab] = useState<Tab>("organization");
  const [feedback, setFeedback] = useState<{ type: "ok" | "err"; text: string } | null>(null);

  // Create org form
  const [newLegalName, setNewLegalName] = useState("");
  const [newDisplayName, setNewDisplayName] = useState("");
  const [newTaxId, setNewTaxId] = useState("");
  const [newContactEmail, setNewContactEmail] = useState("");

  // Edit org form
  const [editLegalName, setEditLegalName] = useState("");
  const [editDisplayName, setEditDisplayName] = useState("");
  const [editTaxId, setEditTaxId] = useState("");
  const [editContactPhone, setEditContactPhone] = useState("");

  // Team
  const [memberships, setMemberships] = useState<OrganizationMembershipItem[]>([]);
  const [invitations, setInvitations] = useState<OrganizationInvitationItem[]>([]);
  const [inviteEmail, setInviteEmail] = useState("");

  // Clinic (Phase 2)
  const [clinic, setClinic] = useState<InstitutionalClinic | null>(null);
  const [clinicName, setClinicName] = useState("");
  const [clinicSlug, setClinicSlug] = useState("");
  const [clinicDescription, setClinicDescription] = useState("");
  const [clinicAddress, setClinicAddress] = useState("");
  const [clinicCity, setClinicCity] = useState("");
  const [clinicProvince, setClinicProvince] = useState("");
  const [clinicPhone, setClinicPhone] = useState("");
  const [clinicTimezone, setClinicTimezone] = useState("America/Argentina/Buenos_Aires");
  const [clinicConfirmation, setClinicConfirmation] = useState<ConfirmationMode>("manual");
  const [clinicSlotInterval, setClinicSlotInterval] = useState(15);
  const [clinicHorizonDays, setClinicHorizonDays] = useState(30);

  // Catalog (Phase 3)
  const [services, setServices] = useState<InstitutionalService[]>([]);
  const [professionals, setProfessionals] = useState<InstitutionalProfessional[]>([]);

  const [svcName, setSvcName] = useState("");
  const [svcDesc, setSvcDesc] = useState("");
  const [svcDuration, setSvcDuration] = useState(45);
  const [svcPriceArs, setSvcPriceArs] = useState(20000);

  const [profFirst, setProfFirst] = useState("");
  const [profLast, setProfLast] = useState("");
  const [profSpecialty, setProfSpecialty] = useState("");
  const [profLicense, setProfLicense] = useState("");
  const [profBio, setProfBio] = useState("");

  const selectedOrg = orgs.find((o) => o.public_id === selectedOrgId) ?? null;
  const isOwner = selectedOrg?.my_role === "owner";
  const isApproved = selectedOrg?.status === "approved";
  const orgDetailsRequestSeq = useRef(0);

  const loadOrganizations = useCallback(async () => {
    setOrgsLoading(true);
    try {
      const data = await listMyOrganizations();
      setOrgs(data);
      const defaultOrg = data.find((o) => o.status === "approved") ?? data[0];
      setSelectedOrgId((prev) => (prev && data.some((o) => o.public_id === prev) ? prev : defaultOrg?.public_id ?? ""));
    } catch (err) {
      setFeedback({ type: "err", text: err instanceof ApiClientError ? err.message : "Error cargando organizaciones." });
    } finally {
      setOrgsLoading(false);
    }
  }, []);

  const loadOrgDetails = useCallback(async (org: OrganizationItem) => {
    const requestId = ++orgDetailsRequestSeq.current;
    setEditLegalName(org.legal_name);
    setEditDisplayName(org.display_name);
    setEditTaxId(org.tax_id ?? "");
    setEditContactPhone(org.contact_phone ?? "");

    try {
      const [mems, clinicData] = await Promise.all([
        listOrganizationMemberships(org.public_id),
        getInstitutionalClinic(org.public_id)
      ]);
      if (orgDetailsRequestSeq.current !== requestId) return;

      setMemberships(mems);
      setClinic(clinicData);

      if (org.my_role === "owner") {
        const invs = await listOrganizationInvitations(org.public_id);
        if (orgDetailsRequestSeq.current !== requestId) return;
        setInvitations(invs);
      } else {
        setInvitations([]);
      }

      if (clinicData) {
        setClinicName(clinicData.name);
        setClinicSlug(clinicData.slug);
        setClinicDescription(clinicData.description ?? "");
        setClinicAddress(clinicData.address_line ?? "");
        setClinicCity(clinicData.city ?? "");
        setClinicProvince(clinicData.province ?? "");
        setClinicPhone(clinicData.phone ?? "");
        setClinicTimezone(clinicData.timezone);
        setClinicConfirmation(clinicData.confirmation_mode);
        setClinicSlotInterval(clinicData.slot_interval_minutes);
        setClinicHorizonDays(clinicData.availability_horizon_days);

        const [svcs, profs] = await Promise.all([
          listServices(org.public_id),
          listProfessionals(org.public_id)
        ]);
        if (orgDetailsRequestSeq.current !== requestId) return;
        setServices(svcs);
        setProfessionals(profs);
      } else {
        setClinicName("");
        setClinicSlug("");
        setClinicDescription("");
        setClinicAddress("");
        setClinicCity("");
        setClinicProvince("");
        setClinicPhone("");
        setClinicTimezone("America/Argentina/Buenos_Aires");
        setClinicConfirmation("manual");
        setClinicSlotInterval(15);
        setClinicHorizonDays(30);
        setServices([]);
        setProfessionals([]);
      }
    } catch (err) {
      if (orgDetailsRequestSeq.current !== requestId) return;
      setFeedback({ type: "err", text: err instanceof ApiClientError ? err.message : "Error cargando detalles." });
    }
  }, []);

  useEffect(() => {
    if (user?.account_type === "clinic_staff") {
      void loadOrganizations();
    }
  }, [user, loadOrganizations]);

  useEffect(() => {
    if (selectedOrg) {
      void loadOrgDetails(selectedOrg);
    }
  }, [selectedOrg, loadOrgDetails]);

  if (loading) return <p className="text-sm text-slate-500">Cargando portal institucional...</p>;
  if (!user) return <Navigate to="/ingresar?tipo=clinic_staff" replace />;
  if (user.account_type !== "clinic_staff") {
    return (
      <div className="rounded-xl border border-amber-200 bg-amber-50 p-6 text-sm text-amber-900">
        Esta sección requiere una cuenta de Personal Institucional.
      </div>
    );
  }

  async function handleCreateOrg(e: FormEvent) {
    e.preventDefault();
    setFeedback(null);
    try {
      const created = await createOrganization({
        legal_name: newLegalName,
        display_name: newDisplayName,
        tax_id: newTaxId || undefined,
        contact_email: newContactEmail || undefined
      });
      setNewLegalName("");
      setNewDisplayName("");
      setNewTaxId("");
      setNewContactEmail("");
      await loadOrganizations();
      setSelectedOrgId(created.public_id);
      setFeedback({ type: "ok", text: `Organización "${created.display_name}" creada como borrador.` });
    } catch (err) {
      setFeedback({ type: "err", text: err instanceof ApiClientError ? err.formatDetails() : "Error al crear." });
    }
  }

  async function handleUpdateOrg(e: FormEvent) {
    e.preventDefault();
    if (!selectedOrg) return;
    setFeedback(null);
    try {
      await updateOrganization(selectedOrg.public_id, {
        legal_name: editLegalName,
        display_name: editDisplayName,
        tax_id: editTaxId || undefined,
        contact_phone: editContactPhone || undefined
      });
      await loadOrganizations();
      setFeedback({ type: "ok", text: "Datos institucionales actualizados." });
    } catch (err) {
      setFeedback({ type: "err", text: err instanceof ApiClientError ? err.formatDetails() : "Error al actualizar." });
    }
  }

  async function handleSubmitReview() {
    if (!selectedOrg) return;
    setFeedback(null);
    try {
      await submitOrganizationForReview(selectedOrg.public_id);
      await loadOrganizations();
      setFeedback({ type: "ok", text: "Organización enviada a revisión administrativa." });
    } catch (err) {
      setFeedback({ type: "err", text: err instanceof ApiClientError ? err.message : "No se pudo enviar." });
    }
  }

  async function handleInvite(e: FormEvent) {
    e.preventDefault();
    if (!selectedOrg) return;
    setFeedback(null);
    try {
      await createOrganizationInvitation(selectedOrg.public_id, inviteEmail);
      setInviteEmail("");
      setInvitations(await listOrganizationInvitations(selectedOrg.public_id));
      setFeedback({ type: "ok", text: "Invitación enviada (ver Letter Opener en desarrollo)." });
    } catch (err) {
      setFeedback({ type: "err", text: err instanceof ApiClientError ? err.message : "Error al invitar." });
    }
  }

  async function handleSaveClinic(e: FormEvent) {
    e.preventDefault();
    if (!selectedOrg) return;
    setFeedback(null);
    const payload = {
      name: clinicName,
      slug: clinicSlug,
      description: clinicDescription || undefined,
      address_line: clinicAddress || undefined,
      city: clinicCity || undefined,
      province: clinicProvince || undefined,
      phone: clinicPhone || undefined,
      timezone: clinicTimezone,
      confirmation_mode: clinicConfirmation,
      slot_interval_minutes: Number(clinicSlotInterval),
      availability_horizon_days: Number(clinicHorizonDays)
    };

    try {
      const saved = clinic
        ? await updateInstitutionalClinic(selectedOrg.public_id, payload)
        : await createInstitutionalClinic(selectedOrg.public_id, payload);
      setClinic(saved);
      await loadOrgDetails(selectedOrg);
      setFeedback({ type: "ok", text: "Clínica guardada correctamente." });
    } catch (err) {
      setFeedback({ type: "err", text: err instanceof ApiClientError ? err.formatDetails() : "Error al guardar clínica." });
    }
  }

  async function handleTogglePublish() {
    if (!selectedOrg || !clinic) return;
    setFeedback(null);
    try {
      const updated = clinic.published
        ? await unpublishClinic(selectedOrg.public_id)
        : await publishClinic(selectedOrg.public_id);
      setClinic(updated);
      setFeedback({
        type: "ok",
        text: updated.published ? "Clínica publicada en el directorio público." : "Clínica despublicada."
      });
    } catch (err) {
      setFeedback({ type: "err", text: err instanceof ApiClientError ? err.formatDetails() : "Error al cambiar publicación." });
    }
  }

  async function handleCreateService(e: FormEvent) {
    e.preventDefault();
    if (!selectedOrg) return;
    setFeedback(null);
    try {
      await createService(selectedOrg.public_id, {
        name: svcName,
        description: svcDesc || undefined,
        duration_minutes: Number(svcDuration),
        price_cents: Math.round(Number(svcPriceArs) * 100),
        currency: "ARS"
      });
      setSvcName("");
      setSvcDesc("");
      setServices(await listServices(selectedOrg.public_id));
      setFeedback({ type: "ok", text: "Servicio creado." });
    } catch (err) {
      setFeedback({ type: "err", text: err instanceof ApiClientError ? err.formatDetails() : "Error creando servicio." });
    }
  }

  async function handleCreateProfessional(e: FormEvent) {
    e.preventDefault();
    if (!selectedOrg) return;
    setFeedback(null);
    try {
      await createProfessional(selectedOrg.public_id, {
        first_name: profFirst,
        last_name: profLast,
        specialty: profSpecialty,
        license_number: profLicense || undefined,
        bio: profBio || undefined
      });
      setProfFirst("");
      setProfLast("");
      setProfSpecialty("");
      setProfLicense("");
      setProfBio("");
      setProfessionals(await listProfessionals(selectedOrg.public_id));
      setFeedback({ type: "ok", text: "Profesional creado." });
    } catch (err) {
      setFeedback({
        type: "err",
        text: err instanceof ApiClientError ? err.formatDetails() : "Error creando profesional."
      });
    }
  }

  async function handleToggleProfService(prof: InstitutionalProfessional, servicePublicId: string) {
    if (!selectedOrg) return;
    const nextIds = prof.service_public_ids.includes(servicePublicId)
      ? prof.service_public_ids.filter((id) => id !== servicePublicId)
      : [...prof.service_public_ids, servicePublicId];

    try {
      const updated = await updateProfessionalServices(selectedOrg.public_id, prof.public_id, nextIds);
      setProfessionals((prev) => prev.map((p) => (p.public_id === updated.public_id ? updated : p)));
      setFeedback({ type: "ok", text: `Servicios actualizados para ${updated.full_name}.` });
    } catch (err) {
      setFeedback({ type: "err", text: err instanceof ApiClientError ? err.message : "Error asignando servicios." });
    }
  }

  return (
    <div className="space-y-6">
      <header className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold text-slate-900">Portal Institucional</h1>
          <p className="text-sm text-slate-600">
            Gestioná tus organizaciones, equipo, clínica, profesionales y servicios.
          </p>
        </div>

        {orgs.length > 0 && (
          <div className="flex items-center gap-2">
            <label htmlFor="org-selector" className="text-xs font-medium text-slate-600">
              Organización activa:
            </label>
            <select
              id="org-selector"
              value={selectedOrgId}
              onChange={(e) => setSelectedOrgId(e.target.value)}
              className="rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-sm"
            >
              {orgs.map((o) => (
                <option key={o.public_id} value={o.public_id}>
                  {o.display_name} ({o.my_role === "owner" ? "Titular" : "Secretaría"} · {t.orgStatuses[o.status]})
                </option>
              ))}
            </select>
          </div>
        )}
      </header>

      {feedback && (
        <div
          role={feedback.type === "err" ? "alert" : "status"}
          className={`rounded-lg border p-3 text-sm ${
            feedback.type === "ok"
              ? "border-emerald-200 bg-emerald-50 text-emerald-900"
              : "border-rose-200 bg-rose-50 text-rose-800"
          }`}
        >
          {feedback.text}
        </div>
      )}

      {orgsLoading ? (
        <p className="text-sm text-slate-500">Cargando organizaciones...</p>
      ) : selectedOrg ? (
        <>
          <div className="flex flex-wrap gap-2 border-b border-slate-200 pb-2">
            {(
              [
                ["organization", "Organización"],
                ["team", "Equipo e Invitaciones"],
                ["clinic", "Clínica (Fase 2)"],
                ["catalog", "Profesionales y Servicios (Fase 3)"],
                ["scheduling", "Agenda y Calendario (Fase 4)"]
              ] as [Tab, string][]
            ).map(([key, label]) => (
              <button
                key={key}
                type="button"
                onClick={() => setTab(key)}
                className={`rounded-lg px-3 py-1.5 text-sm font-medium ${
                  tab === key ? "bg-sky-700 text-white" : "text-slate-600 hover:bg-slate-200"
                }`}
              >
                {label}
              </button>
            ))}
          </div>

          {tab === "organization" && (
            <section className="rounded-xl border border-slate-200 bg-white p-6 shadow-sm space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <h2 className="text-lg font-semibold text-slate-900">{selectedOrg.display_name}</h2>
                  <p className="text-xs text-slate-500">
                    Estado: <strong>{t.orgStatuses[selectedOrg.status]}</strong> · Tu rol:{" "}
                    <strong>{isOwner ? "Titular" : "Secretaría"}</strong>
                  </p>
                </div>
                {isOwner && (selectedOrg.status === "draft" || selectedOrg.status === "rejected") && (
                  <button
                    type="button"
                    onClick={handleSubmitReview}
                    className="rounded-lg bg-emerald-700 px-4 py-2 text-sm font-medium text-white hover:bg-emerald-800"
                  >
                    Enviar a revisión administrativa
                  </button>
                )}
              </div>

              {selectedOrg.rejection_reason && (
                <div className="rounded-lg border border-amber-200 bg-amber-50 p-3 text-sm text-amber-900">
                  Motivo de rechazo anterior: <strong>{selectedOrg.rejection_reason}</strong>
                </div>
              )}

              <form onSubmit={handleUpdateOrg} className="grid gap-4 sm:grid-cols-2">
                <div>
                  <label htmlFor="edit-legal-name" className="block text-xs font-medium text-slate-700">
                    Razón social
                  </label>
                  <input
                    id="edit-legal-name"
                    disabled={!isOwner}
                    required
                    value={editLegalName}
                    onChange={(e) => setEditLegalName(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm disabled:bg-slate-100"
                  />
                </div>
                <div>
                  <label htmlFor="edit-display-name" className="block text-xs font-medium text-slate-700">
                    Nombre comercial
                  </label>
                  <input
                    id="edit-display-name"
                    disabled={!isOwner}
                    required
                    value={editDisplayName}
                    onChange={(e) => setEditDisplayName(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm disabled:bg-slate-100"
                  />
                </div>
                <div>
                  <label htmlFor="edit-tax-id" className="block text-xs font-medium text-slate-700">
                    CUIT / Identificación fiscal
                  </label>
                  <input
                    id="edit-tax-id"
                    disabled={!isOwner}
                    value={editTaxId}
                    onChange={(e) => setEditTaxId(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm disabled:bg-slate-100"
                  />
                </div>
                <div>
                  <label htmlFor="edit-contact-phone" className="block text-xs font-medium text-slate-700">
                    Teléfono institucional
                  </label>
                  <input
                    id="edit-contact-phone"
                    disabled={!isOwner}
                    value={editContactPhone}
                    onChange={(e) => setEditContactPhone(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm disabled:bg-slate-100"
                  />
                </div>
                {isOwner && (
                  <div className="sm:col-span-2">
                    <button
                      type="submit"
                      className="rounded-lg bg-sky-700 px-4 py-2 text-sm font-medium text-white hover:bg-sky-800"
                    >
                      Guardar datos institucionales
                    </button>
                  </div>
                )}
              </form>
            </section>
          )}

          {tab === "team" && (
            <div className="grid gap-6 lg:grid-cols-2">
              <section className="rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
                <h2 className="text-lg font-semibold text-slate-900">Membresías</h2>
                <ul className="mt-4 divide-y divide-slate-200 text-sm">
                  {memberships.map((m) => (
                    <li key={m.public_id} className="flex items-center justify-between gap-2 py-3">
                      <div>
                        <p className="font-medium text-slate-900">
                          {m.user.first_name} {m.user.last_name} ({m.user.email})
                        </p>
                        <p className="text-xs text-slate-500">
                          Rol: {m.role === "owner" ? "Titular" : "Secretaría"} · Estado: {m.status}
                        </p>
                      </div>
                      {isOwner && m.role === "secretary" && m.status === "active" && (
                        <button
                          type="button"
                          onClick={async () => {
                            await revokeOrganizationMembership(selectedOrg.public_id, m.public_id);
                            setMemberships(await listOrganizationMemberships(selectedOrg.public_id));
                            setFeedback({ type: "ok", text: "Membresía de secretaría revocada." });
                          }}
                          className="rounded-lg border border-rose-200 px-3 py-1 text-xs text-rose-700 hover:bg-rose-50"
                        >
                          Revocar
                        </button>
                      )}
                    </li>
                  ))}
                </ul>
              </section>

              <section className="rounded-xl border border-slate-200 bg-white p-6 shadow-sm space-y-4">
                <h2 className="text-lg font-semibold text-slate-900">Invitaciones de secretaría</h2>
                {!isOwner ? (
                  <p className="text-sm text-slate-500">Solo el titular puede emitir o revocar invitaciones.</p>
                ) : !isApproved ? (
                  <p className="text-sm text-amber-800">
                    Las invitaciones se habilitan una vez que la organización esté aprobada (`BR-023`).
                  </p>
                ) : (
                  <form onSubmit={handleInvite} className="flex gap-2">
                    <input
                      type="email"
                      required
                      placeholder="correo.secretaria@clinica.test"
                      value={inviteEmail}
                      onChange={(e) => setInviteEmail(e.target.value)}
                      className="flex-1 rounded-lg border border-slate-300 px-3 py-2 text-sm"
                    />
                    <button
                      type="submit"
                      className="rounded-lg bg-sky-700 px-4 py-2 text-sm font-medium text-white hover:bg-sky-800"
                    >
                      Invitar
                    </button>
                  </form>
                )}

                {isOwner && invitations.length > 0 && (
                  <ul className="divide-y divide-slate-200 text-sm">
                    {invitations.map((inv) => (
                      <li key={inv.public_id} className="flex items-center justify-between py-2.5">
                        <div>
                          <p className="font-medium text-slate-800">{inv.email}</p>
                          <p className="text-xs text-slate-500">Estado: {inv.status}</p>
                        </div>
                        {inv.status === "pending" && (
                          <button
                            type="button"
                            onClick={async () => {
                              await revokeOrganizationInvitation(selectedOrg.public_id, inv.public_id);
                              setInvitations(await listOrganizationInvitations(selectedOrg.public_id));
                            }}
                            className="rounded border border-rose-200 px-2.5 py-1 text-xs text-rose-700"
                          >
                            Revocar
                          </button>
                        )}
                      </li>
                    ))}
                  </ul>
                )}
              </section>
            </div>
          )}

          {tab === "clinic" && (
            <section className="rounded-xl border border-slate-200 bg-white p-6 shadow-sm space-y-5">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <h2 className="text-lg font-semibold text-slate-900">
                    {clinic ? `Clínica: ${clinic.name}` : "Configurar clínica de la organización"}
                  </h2>
                  {clinic && (
                    <p className="text-xs text-slate-500">
                      Publicación: <strong>{clinic.published ? "Publicada" : "No publicada"}</strong> · Visible al público:{" "}
                      <strong>{clinic.publicly_visible ? "Sí" : "No"}</strong>
                    </p>
                  )}
                </div>

                {clinic && (
                  <div className="flex items-center gap-3">
                    {clinic.publicly_visible && (
                      <Link
                        to={`/clinicas/${clinic.slug}`}
                        className="text-xs font-medium text-sky-700 hover:underline"
                      >
                        Ver página pública →
                      </Link>
                    )}
                    {isOwner && (
                      <button
                        type="button"
                        disabled={!clinic.published && !isApproved}
                        onClick={handleTogglePublish}
                        className="rounded-lg bg-emerald-700 px-3 py-1.5 text-xs font-medium text-white hover:bg-emerald-800 disabled:opacity-50"
                      >
                        {clinic.published ? "Despublicar clínica" : "Publicar clínica"}
                      </button>
                    )}
                  </div>
                )}
              </div>

              <form onSubmit={handleSaveClinic} className="grid gap-4 sm:grid-cols-2">
                <div>
                  <label htmlFor="clinic-name" className="block text-xs font-medium text-slate-700">
                    Nombre de la clínica
                  </label>
                  <input
                    id="clinic-name"
                    required
                    disabled={!isOwner}
                    value={clinicName}
                    onChange={(e) => setClinicName(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm disabled:bg-slate-100"
                  />
                </div>
                <div>
                  <label htmlFor="clinic-slug" className="block text-xs font-medium text-slate-700">
                    Slug público (ej. kine-palermo)
                  </label>
                  <input
                    id="clinic-slug"
                    required
                    disabled={!isOwner}
                    value={clinicSlug}
                    onChange={(e) => setClinicSlug(e.target.value.toLowerCase())}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm disabled:bg-slate-100"
                  />
                </div>
                <div className="sm:col-span-2">
                  <label htmlFor="clinic-desc" className="block text-xs font-medium text-slate-700">
                    Descripción
                  </label>
                  <textarea
                    id="clinic-desc"
                    rows={2}
                    disabled={!isOwner}
                    value={clinicDescription}
                    onChange={(e) => setClinicDescription(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm disabled:bg-slate-100"
                  />
                </div>
                <div>
                  <label htmlFor="clinic-address" className="block text-xs font-medium text-slate-700">
                    Dirección (requerida para publicar)
                  </label>
                  <input
                    id="clinic-address"
                    disabled={!isOwner}
                    value={clinicAddress}
                    onChange={(e) => setClinicAddress(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm disabled:bg-slate-100"
                  />
                </div>
                <div>
                  <label htmlFor="clinic-city" className="block text-xs font-medium text-slate-700">
                    Ciudad
                  </label>
                  <input
                    id="clinic-city"
                    disabled={!isOwner}
                    value={clinicCity}
                    onChange={(e) => setClinicCity(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm disabled:bg-slate-100"
                  />
                </div>
                <div>
                  <label htmlFor="clinic-province" className="block text-xs font-medium text-slate-700">
                    Provincia
                  </label>
                  <input
                    id="clinic-province"
                    disabled={!isOwner}
                    value={clinicProvince}
                    onChange={(e) => setClinicProvince(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm disabled:bg-slate-100"
                  />
                </div>
                <div>
                  <label htmlFor="clinic-phone" className="block text-xs font-medium text-slate-700">
                    Teléfono
                  </label>
                  <input
                    id="clinic-phone"
                    disabled={!isOwner}
                    value={clinicPhone}
                    onChange={(e) => setClinicPhone(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm disabled:bg-slate-100"
                  />
                </div>
                <div>
                  <label htmlFor="clinic-tz" className="block text-xs font-medium text-slate-700">
                    Zona horaria IANA
                  </label>
                  <input
                    id="clinic-tz"
                    required
                    disabled={!isOwner}
                    value={clinicTimezone}
                    onChange={(e) => setClinicTimezone(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm disabled:bg-slate-100"
                  />
                </div>
                <div>
                  <label htmlFor="clinic-conf" className="block text-xs font-medium text-slate-700">
                    Confirmación de turnos
                  </label>
                  <select
                    id="clinic-conf"
                    disabled={!isOwner}
                    value={clinicConfirmation}
                    onChange={(e) => setClinicConfirmation(e.target.value as ConfirmationMode)}
                    className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm disabled:bg-slate-100"
                  >
                    <option value="manual">Manual</option>
                    <option value="automatic">Automática</option>
                  </select>
                </div>
                <div>
                  <label htmlFor="clinic-interval" className="block text-xs font-medium text-slate-700">
                    Intervalo de turnos (minutos, múltiplo de 5)
                  </label>
                  <select
                    id="clinic-interval"
                    disabled={!isOwner}
                    value={clinicSlotInterval}
                    onChange={(e) => setClinicSlotInterval(Number(e.target.value))}
                    className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm disabled:bg-slate-100"
                  >
                    {[5, 10, 15, 20, 30, 45, 60].map((val) => (
                      <option key={val} value={val}>
                        Cada {val} minutos
                      </option>
                    ))}
                  </select>
                </div>
                <div>
                  <label htmlFor="clinic-horizon" className="block text-xs font-medium text-slate-700">
                    Horizonte de disponibilidad pública (días)
                  </label>
                  <input
                    id="clinic-horizon"
                    type="number"
                    min={1}
                    max={365}
                    required
                    disabled={!isOwner}
                    value={clinicHorizonDays}
                    onChange={(e) => setClinicHorizonDays(Number(e.target.value))}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm disabled:bg-slate-100"
                  />
                </div>
                {isOwner && (
                  <div className="sm:col-span-2">
                    <button
                      type="submit"
                      className="rounded-lg bg-sky-700 px-4 py-2 text-sm font-medium text-white hover:bg-sky-800"
                    >
                      {clinic ? "Guardar cambios de la clínica" : "Crear clínica"}
                    </button>
                  </div>
                )}
              </form>
            </section>
          )}

          {tab === "catalog" && (
            <div className="space-y-6">
              {!clinic ? (
                <div className="rounded-xl border border-amber-200 bg-amber-50 p-5 text-sm text-amber-900">
                  Primero configurá la clínica en la pestaña &ldquo;Clínica (Fase 2)&rdquo; para gestionar servicios y profesionales.
                </div>
              ) : (
                <div className="grid gap-6 lg:grid-cols-2">
                  <section className="rounded-xl border border-slate-200 bg-white p-6 shadow-sm space-y-4">
                    <h2 className="text-lg font-semibold text-slate-900">Servicios</h2>
                    {isApproved ? (
                      <form onSubmit={handleCreateService} className="space-y-3 rounded-lg bg-slate-50 p-4">
                        <input
                          required
                          placeholder="Nombre del servicio (ej. Kinesiología Deportiva)"
                          value={svcName}
                          onChange={(e) => setSvcName(e.target.value)}
                          className="w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm"
                        />
                        <input
                          placeholder="Descripción breve (opcional)"
                          value={svcDesc}
                          onChange={(e) => setSvcDesc(e.target.value)}
                          className="w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm"
                        />
                        <div className="grid grid-cols-2 gap-3">
                          <div>
                            <label htmlFor="svc-dur" className="block text-xs text-slate-600">
                              Duración (min)
                            </label>
                            <input
                              id="svc-dur"
                              type="number"
                              min={5}
                              max={480}
                              required
                              value={svcDuration}
                              onChange={(e) => setSvcDuration(Number(e.target.value))}
                              className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-sm"
                            />
                          </div>
                          <div>
                            <label htmlFor="svc-price" className="block text-xs text-slate-600">
                              Precio (ARS)
                            </label>
                            <input
                              id="svc-price"
                              type="number"
                              min={0}
                              required
                              value={svcPriceArs}
                              onChange={(e) => setSvcPriceArs(Number(e.target.value))}
                              className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-sm"
                            />
                          </div>
                        </div>
                        <button
                          type="submit"
                          className="rounded-lg bg-sky-700 px-3 py-1.5 text-xs font-medium text-white hover:bg-sky-800"
                        >
                          Agregar servicio
                        </button>
                      </form>
                    ) : (
                      <p className="text-xs text-amber-800">La organización debe estar aprobada para crear o editar servicios.</p>
                    )}

                    <ul className="divide-y divide-slate-200 text-sm">
                      {services.length === 0 ? (
                        <li className="py-3 text-slate-500">Sin servicios cargados todavía.</li>
                      ) : (
                        services.map((svc) => (
                          <li key={svc.public_id} className="flex items-center justify-between gap-2 py-3">
                            <div>
                              <p className="font-medium text-slate-900">
                                {svc.name} {!svc.active && <span className="text-xs text-slate-400">(Inactivo)</span>}
                              </p>
                              <p className="text-xs text-slate-500">
                                {svc.duration_minutes} min · ${(svc.price_cents / 100).toLocaleString("es-AR")} {svc.currency}
                              </p>
                            </div>
                            {isApproved && (
                              <button
                                type="button"
                                onClick={async () => {
                                  const updated = await updateService(selectedOrg.public_id, svc.public_id, {
                                    active: !svc.active
                                  });
                                  setServices((prev) => prev.map((s) => (s.public_id === updated.public_id ? updated : s)));
                                }}
                                className="rounded border border-slate-300 px-2.5 py-1 text-xs text-slate-700"
                              >
                                {svc.active ? "Desactivar" : "Activar"}
                              </button>
                            )}
                          </li>
                        ))
                      )}
                    </ul>
                  </section>

                  <section className="rounded-xl border border-slate-200 bg-white p-6 shadow-sm space-y-4">
                    <h2 className="text-lg font-semibold text-slate-900">Profesionales y asignación de servicios</h2>
                    {isApproved ? (
                      <form onSubmit={handleCreateProfessional} className="space-y-3 rounded-lg bg-slate-50 p-4">
                        <div className="grid grid-cols-2 gap-3">
                          <input
                            required
                            placeholder="Nombre"
                            value={profFirst}
                            onChange={(e) => setProfFirst(e.target.value)}
                            className="rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm"
                          />
                          <input
                            required
                            placeholder="Apellido"
                            value={profLast}
                            onChange={(e) => setProfLast(e.target.value)}
                            className="rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm"
                          />
                        </div>
                        <div className="grid grid-cols-2 gap-3">
                          <input
                            required
                            placeholder="Especialidad"
                            value={profSpecialty}
                            onChange={(e) => setProfSpecialty(e.target.value)}
                            className="rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm"
                          />
                          <input
                            placeholder="Matrícula (opcional)"
                            value={profLicense}
                            onChange={(e) => setProfLicense(e.target.value)}
                            className="rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm"
                          />
                        </div>
                        <input
                          placeholder="Reseña breve (opcional)"
                          value={profBio}
                          onChange={(e) => setProfBio(e.target.value)}
                          className="w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm"
                        />
                        <button
                          type="submit"
                          className="rounded-lg bg-sky-700 px-3 py-1.5 text-xs font-medium text-white hover:bg-sky-800"
                        >
                          Agregar profesional
                        </button>
                      </form>
                    ) : (
                      <p className="text-xs text-amber-800">La organización debe estar aprobada para gestionar profesionales.</p>
                    )}

                    <ul className="divide-y divide-slate-200 text-sm">
                      {professionals.length === 0 ? (
                        <li className="py-3 text-slate-500">Sin profesionales cargados todavía.</li>
                      ) : (
                        professionals.map((prof) => (
                          <li key={prof.public_id} className="space-y-2 py-3">
                            <div className="flex items-center justify-between gap-2">
                              <div>
                                <p className="font-medium text-slate-900">
                                  {prof.full_name}{" "}
                                  {!prof.active && <span className="text-xs text-slate-400">(Inactivo)</span>}
                                </p>
                                <p className="text-xs text-slate-500">
                                  {prof.specialty}
                                  {prof.license_number ? ` · Matrícula ${prof.license_number}` : ""}
                                </p>
                              </div>
                              {isApproved && (
                                <button
                                  type="button"
                                  onClick={async () => {
                                    const updated = await updateProfessional(selectedOrg.public_id, prof.public_id, {
                                      active: !prof.active
                                    });
                                    setProfessionals((prev) =>
                                      prev.map((p) => (p.public_id === updated.public_id ? updated : p))
                                    );
                                  }}
                                  className="rounded border border-slate-300 px-2.5 py-1 text-xs text-slate-700"
                                >
                                  {prof.active ? "Desactivar" : "Activar"}
                                </button>
                              )}
                            </div>

                            {services.length > 0 && (
                              <div className="flex flex-wrap gap-2">
                                {services.map((svc) => (
                                  <label
                                    key={svc.public_id}
                                    className="inline-flex items-center gap-1.5 rounded-full border border-slate-200 bg-slate-50 px-2.5 py-1 text-xs text-slate-700"
                                  >
                                    <input
                                      type="checkbox"
                                      disabled={!isApproved}
                                      checked={prof.service_public_ids.includes(svc.public_id)}
                                      onChange={() => void handleToggleProfService(prof, svc.public_id)}
                                    />
                                    {svc.name}
                                  </label>
                                ))}
                              </div>
                            )}
                          </li>
                        ))
                      )}
                    </ul>
                  </section>
                </div>
              )}
            </div>
          )}
          {tab === "scheduling" && (
            <div>
              {!clinic ? (
                <div className="rounded-xl border border-amber-200 bg-amber-50 p-5 text-sm text-amber-900">
                  Primero configurá la clínica en la pestaña &ldquo;Clínica (Fase 2)&rdquo; para gestionar agendas.
                </div>
              ) : (
                <ClinicSchedulingPanel
                  orgPublicId={selectedOrg.public_id}
                  clinic={clinic}
                  professionals={professionals}
                  canMutate={isApproved}
                  onFeedback={setFeedback}
                />
              )}
            </div>
          )}
        </>
      ) : (
        <div className="rounded-xl border border-dashed border-slate-300 bg-white p-6 text-sm text-slate-600">
          Todavía no pertenecés a ninguna organización. Creá tu primera organización abajo o aceptá una invitación.
        </div>
      )}

      <section className="rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
        <h2 className="text-base font-semibold text-slate-900">Registrar nueva organización</h2>
        <form onSubmit={handleCreateOrg} className="mt-4 grid gap-3 sm:grid-cols-2">
          <input
            required
            placeholder="Razón social (ej. Rehabilitación Norte S.R.L.)"
            value={newLegalName}
            onChange={(e) => setNewLegalName(e.target.value)}
            className="rounded-lg border border-slate-300 px-3 py-2 text-sm"
          />
          <input
            required
            placeholder="Nombre comercial (ej. Kine Norte)"
            value={newDisplayName}
            onChange={(e) => setNewDisplayName(e.target.value)}
            className="rounded-lg border border-slate-300 px-3 py-2 text-sm"
          />
          <input
            placeholder="CUIT (opcional)"
            value={newTaxId}
            onChange={(e) => setNewTaxId(e.target.value)}
            className="rounded-lg border border-slate-300 px-3 py-2 text-sm"
          />
          <input
            type="email"
            placeholder="Email institucional (opcional)"
            value={newContactEmail}
            onChange={(e) => setNewContactEmail(e.target.value)}
            className="rounded-lg border border-slate-300 px-3 py-2 text-sm"
          />
          <div className="sm:col-span-2">
            <button
              type="submit"
              className="rounded-lg bg-slate-900 px-4 py-2 text-sm font-medium text-white hover:bg-slate-800"
            >
              Crear organización en borrador
            </button>
          </div>
        </form>
      </section>
    </div>
  );
}
