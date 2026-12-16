import type { ClinicMembership } from "../api/client";

export interface OperationalCapabilities {
  readClinic: boolean;
  readProfessionals: boolean;
  manageProfessionals: boolean;
  readServices: boolean;
  readOwnServices: boolean;
  manageServices: boolean;
  readAssociations: boolean;
  manageAssociations: boolean;
  readAllSchedules: boolean;
  readOwnSchedule: boolean;
  readSchedules: boolean;
  manageSchedules: boolean;
  listMemberships: boolean;
  manageMemberships: boolean;
  readAccountLinkage: boolean;
  manageAccountLinkage: boolean;
}

const none: OperationalCapabilities = {
  readClinic: false,
  readProfessionals: false,
  manageProfessionals: false,
  readServices: false,
  readOwnServices: false,
  manageServices: false,
  readAssociations: false,
  manageAssociations: false,
  readAllSchedules: false,
  readOwnSchedule: false,
  readSchedules: false,
  manageSchedules: false,
  listMemberships: false,
  manageMemberships: false,
  readAccountLinkage: false,
  manageAccountLinkage: false,
};

export function deriveCapabilities(membership?: ClinicMembership): OperationalCapabilities {
  if (!membership || membership.status !== "active") return { ...none };
  const roles = new Set(membership.roles);
  const owner = roles.has("owner");
  const secretary = roles.has("secretary");
  const professional = roles.has("professional");
  return {
    readClinic: owner || secretary || professional,
    readProfessionals: owner || secretary,
    manageProfessionals: owner,
    readServices: owner || secretary,
    readOwnServices: owner || professional,
    manageServices: owner,
    readAssociations: owner || secretary,
    manageAssociations: owner,
    readAllSchedules: owner || secretary,
    readOwnSchedule: professional,
    readSchedules: owner || secretary || professional,
    manageSchedules: owner,
    listMemberships: owner || secretary,
    manageMemberships: owner,
    readAccountLinkage: owner,
    manageAccountLinkage: owner,
  };
}

export function effectiveRoles(membership?: ClinicMembership): string[] {
  return membership?.status === "active"
    ? membership.roles.filter((role) => ["owner", "secretary", "professional"].includes(role))
    : [];
}
