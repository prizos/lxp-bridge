-- These are 32-bit bitfields, so codes using bit 31 (eg E031) didn't fit in INTEGER
ALTER TABLE inputs
  ALTER COLUMN fault_code TYPE BIGINT,
  ALTER COLUMN warning_code TYPE BIGINT;
