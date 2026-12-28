// DADOS DEMONSTRATIVOS: nomes e contactos fictícios, sem correspondência com pessoas reais.
// Estrutura compatível com o formulário de cadastro (modelo `inscritos`); será substituída pela base de dados (SQLite via Tauri).
// Idade não é guardada: calcula-se a partir de `dataNascimento`.
// [nome, nascimento, estudante, classe, escola, profissão, morada, telefone, telefoneAlt, telefoneResponsável, dataRegisto]
const linhas = [
  ["Maria João António", "2001-03-14", "sim", "Licenciatura, 3.º ano", "Instituto Superior Exemplo", "", "Bairro Exemplo A, Rua 1", "923 000 101", "", "", "2026-01-12"],
  ["João Manuel da Silva", "1994-07-02", "nao", "", "", "Electricista", "Bairro Exemplo B, Rua 4", "923 000 102", "912 000 102", "", "2026-01-19"],
  ["Isabel Fernandes", "2009-11-23", "sim", "9.ª classe", "Escola Exemplo n.º 1", "", "Bairro Exemplo A, Rua 7", "923 000 103", "", "912 000 903", "2026-02-03"],
  ["Pedro Augusto Kiala", "1988-05-30", "nao", "", "", "Motorista", "Bairro Exemplo C, Rua 2", "923 000 104", "", "", "2026-02-10"],
  ["Ana Paula Gomes", "2003-09-09", "sim", "12.ª classe", "Liceu Exemplo", "", "Bairro Exemplo B, Rua 9", "923 000 105", "", "", "2026-02-24"],
  ["Carlos Alberto Mendes", "1979-01-18", "nao", "", "", "Comerciante", "Bairro Exemplo D, Rua 3", "923 000 106", "", "", "2026-03-05"],
  ["Luzia Domingos Pedro", "2010-04-11", "sim", "8.ª classe", "Escola Exemplo n.º 2", "", "Bairro Exemplo C, Rua 5", "923 000 107", "", "912 000 907", "2026-03-17"],
  ["Francisco Tomás Bento", "1999-12-01", "nao", "", "", "Pedreiro", "Bairro Exemplo A, Rua 12", "923 000 108", "", "", "2026-03-30"],
  ["Teresa Miguel Cardoso", "2002-06-25", "sim", "Licenciatura, 2.º ano", "Instituto Superior Exemplo", "", "Bairro Exemplo E, Rua 1", "923 000 109", "912 000 109", "", "2026-04-08"],
  ["Domingos Paulo Neto", "1985-08-14", "nao", "", "", "Professor", "Bairro Exemplo B, Rua 6", "923 000 110", "", "", "2026-04-21"],
  ["Esperança Lopes Gaspar", "2007-02-02", "sim", "11.ª classe", "Liceu Exemplo", "", "Bairro Exemplo D, Rua 8", "923 000 111", "", "912 000 911", "2026-05-06"],
  ["Manuel Baptista Quissanga", "1992-10-19", "nao", "", "", "Soldador", "Bairro Exemplo C, Rua 10", "923 000 112", "", "", "2026-05-20"],
  ["Joana Cristina Vieira", "2000-07-07", "nao", "", "", "Enfermeira", "Bairro Exemplo E, Rua 4", "923 000 113", "", "", "2026-06-02"],
  ["Adriano Filipe Sebastião", "2004-03-28", "sim", "Licenciatura, 1.º ano", "Universidade Exemplo", "", "Bairro Exemplo A, Rua 3", "923 000 114", "", "", "2026-06-16"],
  ["Rosa Maria Capita", "1976-09-15", "nao", "", "", "Costureira", "Bairro Exemplo B, Rua 11", "923 000 115", "", "", "2026-07-01"],
  ["Sebastião Gonçalves Dala", "2011-01-30", "sim", "7.ª classe", "Escola Exemplo n.º 1", "", "Bairro Exemplo D, Rua 2", "923 000 116", "", "912 000 916", "2026-07-14"],
  ["Beatriz Samuel Cunha", "1997-11-05", "nao", "", "", "Contabilista", "Bairro Exemplo C, Rua 6", "923 000 117", "912 000 117", "", "2026-08-04"],
  ["Víctor Hugo Zua", "2005-05-17", "sim", "13.ª classe", "Instituto Médio Exemplo", "", "Bairro Exemplo E, Rua 9", "923 000 118", "", "", "2026-08-18"],
  ["Filomena Armando Luís", "1990-04-22", "nao", "", "", "Agricultora", "Bairro Exemplo A, Rua 8", "923 000 119", "", "", "2026-09-09"],
  ["Gabriel Nsimba Tavares", "2008-12-12", "sim", "10.ª classe", "Liceu Exemplo", "", "Bairro Exemplo B, Rua 2", "923 000 120", "", "912 000 920", "2026-09-23"],
  ["Helena Prata Monteiro", "1983-06-03", "nao", "", "", "Secretária", "Bairro Exemplo D, Rua 5", "923 000 121", "", "", "2026-10-07"],
  ["Ricardo Jorge Kassoma", "2001-08-29", "sim", "Licenciatura, 4.º ano", "Universidade Exemplo", "", "Bairro Exemplo C, Rua 1", "923 000 122", "", "", "2026-11-11"],
  ["Madalena Sousa Ngola", "1995-02-14", "nao", "", "", "", "", "923 000 123", "", "", "2026-12-02"],
  ["Paulo Eduardo Chimuco", "2006-10-10", "sim", "12.ª classe", "Liceu Exemplo", "", "Bairro Exemplo E, Rua 7", "923 000 124", "", "", "2026-12-18"],
];

export const inscritosDemo = linhas.map((l, i) => ({
  id: i + 1,
  numeroInscricao: `CAP0001/2026/${String(i + 1).padStart(5, "0")}`,
  nomeCompleto: l[0],
  dataNascimento: l[1],
  estudante: l[2],
  classeEscolar: l[3],
  escola: l[4],
  profissao: l[5],
  morada: l[6],
  telefonePrincipal: l[7],
  telefoneAlternativo: l[8],
  telefoneResponsavel: l[9],
  dataRegisto: l[10],
  estado: "Registado",
  documentos: { fotografia: true, bi: true }, // disponibilidade; o conteúdo nunca é carregado aqui
}));
