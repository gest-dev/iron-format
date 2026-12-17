-- IronFormat schema v2: tarefas aguardando o usuário clicar em "Converter".
ALTER TABLE jobs ADD COLUMN held INTEGER NOT NULL DEFAULT 0;
