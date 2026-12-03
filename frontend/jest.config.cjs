module.exports = {
  preset: "ts-jest/presets/default-esm",
  testEnvironment: "jsdom",
  extensionsToTreatAsEsm: [".ts", ".tsx"],
  collectCoverageFrom: ["src/**/*.{ts,tsx}", "!src/main.tsx"],
};
