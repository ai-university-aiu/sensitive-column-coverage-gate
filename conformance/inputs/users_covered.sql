-- Synthetic example table
CREATE TABLE users (
  identifier BIGINT PRIMARY KEY,
  email VARCHAR(200) NOT NULL,
  birth_date DATE,
  full_name TEXT
);
