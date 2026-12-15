-- These are 32-bit bitfields, so codes using bit 31 (eg E031) didn't fit in INTEGER
ALTER TABLE inputs
  MODIFY fault_code BIGINT NOT NULL DEFAULT 0,
  MODIFY warning_code BIGINT NOT NULL DEFAULT 0;
