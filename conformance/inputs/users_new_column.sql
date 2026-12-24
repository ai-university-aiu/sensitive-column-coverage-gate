-- Synthetic example table
CREATE TABLE users (
  identifier BIGINT PRIMARY KEY,
  email VARCHAR(200) NOT NULL,
  birth_date DATE,
  full_name TEXT
);
ALTER TABLE users ADD COLUMN phone_number TEXT;
