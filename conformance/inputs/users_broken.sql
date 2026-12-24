-- Synthetic example table
CREATE TABLE users (
  identifier BIGINT PRIMARY KEY,
  email VARCHAR(200) NOT NULL,
  birth_date DATE,
  full_name TEXT
);
CREATE TABLE b AS SELECT * FROM users;
