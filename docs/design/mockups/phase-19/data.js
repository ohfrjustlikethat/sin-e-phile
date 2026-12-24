/* Phase 19 mockups (19.2): real catalogue facts, read from the development catalogue
 * (data/sinephile.db, 2026-12-24) by a read-only script: titles, years, runtimes, IMDb
 * ratings, credits, genres, Wikidata countries and synopses. Nothing here is invented
 * except a profile's state (what is half-watched, the reasons a pick gives), which a
 * mockup needs and a catalogue does not have.
 *
 * Artwork: the public-domain stills of ../assets (frames from Internet Archive films,
 * Phase 2). Every other title is shown typographically, as a keyless install shows it.
 */
const DATA = {
 "loved": [
  {
   "id": 105723,
   "kind": "film",
   "title": "The Shawshank Redemption",
   "year": 1994,
   "runtime": 142,
   "rating": 9.3,
   "directors": [
    "Frank Darabont"
   ],
   "cast": [
    "Tim Robbins",
    "Morgan Freeman",
    "Bob Gunton",
    "William Sadler",
    "Clancy Brown",
    "Gil Bellows"
   ],
   "genres": [
    "Drama"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "The Shawshank Redemption is a 1994 American drama film written and directed by Frank Darabont, based on the 1982 Stephen King novella Rita Hayworth and Shawshank Redemption. The film tells the story of banker Andy Dufresne (Tim Robbins), who is sentenced to life in Shawshank State Penitentiary for the murders of his wife and her lover, despite his claims of innocence.",
   "votes": 3264913
  },
  {
   "id": 400612,
   "kind": "film",
   "title": "The Dark Knight",
   "year": 2008,
   "runtime": 152,
   "rating": 9.1,
   "directors": [
    "Christopher Nolan"
   ],
   "cast": [
    "Christian Bale",
    "Heath Ledger",
    "Aaron Eckhart",
    "Michael Caine",
    "Maggie Gyllenhaal",
    "Gary Oldman"
   ],
   "genres": [
    "Crime",
    "Thriller"
   ],
   "countries": [
    "United Kingdom",
    "United States"
   ],
   "synopsis": "The Dark Knight is a 2008 superhero film directed by Christopher Nolan, who co-wrote the screenplay with his brother Jonathan. Based on the DC Comics superhero Batman, it is the sequel to Batman Begins (2005), and the second installment in The Dark Knight trilogy.",
   "votes": 3250707
  },
  {
   "id": 814739,
   "kind": "film",
   "title": "Inception",
   "year": 2010,
   "runtime": 148,
   "rating": 8.8,
   "directors": [
    "Christopher Nolan"
   ],
   "cast": [
    "Leonardo DiCaprio",
    "Joseph Gordon-Levitt",
    "Elliot Page",
    "Ken Watanabe",
    "Tom Hardy",
    "Dileep Rao"
   ],
   "genres": [
    "Adventure",
    "Sci-Fi",
    "Thriller"
   ],
   "countries": [
    "United Kingdom",
    "United States"
   ],
   "synopsis": "Inception is a 2010  science fiction heist film written and directed by Christopher Nolan, who also produced it with his wife Emma Thomas. The film stars Leonardo DiCaprio as a professional thief who steals information by infiltrating his targets' subconscious. He is offered a chance to have his criminal history erased as payment for implanting an idea into a target's subconscious.",
   "votes": 2889701
  },
  {
   "id": 126251,
   "kind": "film",
   "title": "Fight Club",
   "year": 1999,
   "runtime": 139,
   "rating": 8.8,
   "directors": [
    "David Fincher"
   ],
   "cast": [
    "Brad Pitt",
    "Edward Norton",
    "Meat Loaf",
    "Zach Grenier",
    "Richmond Arquette",
    "David Andrews"
   ],
   "genres": [
    "Crime",
    "Drama",
    "Thriller"
   ],
   "countries": [
    "Germany",
    "United States"
   ],
   "synopsis": "Fight Club is a 1999 American film directed by David Fincher and starring Brad Pitt, Edward Norton, and Helena Bonham Carter. It is based on the 1996 novel Fight Club by Chuck Palahniuk. Norton plays the unnamed narrator, who is discontented with his white-collar job.",
   "votes": 2683725
  },
  {
   "id": 442598,
   "kind": "film",
   "title": "Interstellar",
   "year": 2014,
   "runtime": 169,
   "rating": 8.7,
   "directors": [
    "Christopher Nolan"
   ],
   "cast": [
    "Matthew McConaughey",
    "Anne Hathaway",
    "Jessica Chastain",
    "Mackenzie Foy",
    "Ellen Burstyn",
    "John Lithgow"
   ],
   "genres": [
    "Adventure",
    "Drama",
    "Sci-Fi"
   ],
   "countries": [
    "United Kingdom",
    "United States"
   ],
   "synopsis": "Interstellar is a 2014 epic science fiction film directed by Christopher Nolan, who co-wrote the screenplay with his brother, Jonathan Nolan. It features an ensemble cast led by Matthew McConaughey, Anne Hathaway, Jessica Chastain, Bill Irwin, Ellen Burstyn, and Michael Caine.",
   "votes": 2634427
  },
  {
   "id": 104472,
   "kind": "film",
   "title": "Forrest Gump",
   "year": 1994,
   "runtime": 142,
   "rating": 8.8,
   "directors": [
    "Robert Zemeckis"
   ],
   "cast": [
    "Tom Hanks",
    "Robin Wright",
    "Gary Sinise",
    "Sally Field",
    "Rebecca Williams",
    "Michael Conner Humphreys"
   ],
   "genres": [
    "Drama",
    "Romance"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Forrest Gump is a 1994 American comedy-drama film directed by Robert Zemeckis. An adaptation of the 1986 novel of the same name by Winston Groom, the film's screenplay was written by Eric Roth. It stars Tom Hanks in the title role, alongside Robin Wright, Gary Sinise, Mykelti Williamson, and Sally Field in lead roles.",
   "votes": 2553318
  },
  {
   "id": 105485,
   "kind": "film",
   "title": "Pulp Fiction",
   "year": 1994,
   "runtime": 154,
   "rating": 8.8,
   "directors": [
    "Quentin Tarantino"
   ],
   "cast": [
    "John Travolta",
    "Uma Thurman",
    "Samuel L. Jackson",
    "Bruce Willis",
    "Tim Roth",
    "Amanda Plummer"
   ],
   "genres": [
    "Crime",
    "Drama"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Pulp Fiction is a 1994 American crime film written and directed by Quentin Tarantino from a story he conceived with Roger Avary. It tells four intertwining tales of crime and violence in Los Angeles. The film stars John Travolta, Samuel L. Jackson, Bruce Willis, Tim Roth, Ving Rhames, and Uma Thurman.",
   "votes": 2483573
  },
  {
   "id": 123264,
   "kind": "film",
   "title": "The Matrix",
   "year": 1999,
   "runtime": 136,
   "rating": 8.7,
   "directors": [
    "Lana Wachowski",
    "Lilly Wachowski"
   ],
   "cast": [
    "Keanu Reeves",
    "Laurence Fishburne",
    "Carrie-Anne Moss",
    "Hugo Weaving",
    "Gloria Foster",
    "Joe Pantoliano"
   ],
   "genres": [
    "Action",
    "Sci-Fi"
   ],
   "countries": [
    "Australia",
    "United States"
   ],
   "synopsis": "The Matrix is a 1999 science fiction action film written and directed by the Wachowskis. The first installment in the Matrix film series, it stars Keanu Reeves, Laurence Fishburne, Carrie-Anne Moss, Hugo Weaving, and Joe Pantoliano. It depicts a dystopian future in which humanity is unknowingly trapped inside the Matrix, a simulated reality created by intelligent machines.",
   "votes": 2294151
  },
  {
   "id": 66575,
   "kind": "film",
   "title": "The Godfather",
   "year": 1972,
   "runtime": 175,
   "rating": 9.2,
   "directors": [
    "Francis Ford Coppola"
   ],
   "cast": [
    "Marlon Brando",
    "Al Pacino",
    "James Caan",
    "Diane Keaton",
    "Richard S. Castellano",
    "Robert Duvall"
   ],
   "genres": [
    "Crime",
    "Drama"
   ],
   "countries": [
    "Italy",
    "United States"
   ],
   "synopsis": "The Godfather is a 1972 American epic gangster film directed by Francis Ford Coppola, who co-wrote the screenplay with Mario Puzo based on Puzo's best-selling 1969 novel. The film features an ensemble cast that includes Marlon Brando, Al Pacino, James Caan, Richard Castellano, Robert Duvall, Sterling Hayden, John Marley, Richard Conte and Diane Keaton.",
   "votes": 2272484
  },
  {
   "id": 114500,
   "kind": "film",
   "title": "The Lord of the Rings: The Fellowship of the Ring",
   "year": 2001,
   "runtime": 178,
   "rating": 8.9,
   "directors": [
    "Peter Jackson"
   ],
   "cast": [
    "Elijah Wood",
    "Ian McKellen",
    "Orlando Bloom",
    "Sean Bean",
    "Alan Howard",
    "Noel Appleby"
   ],
   "genres": [
    "Adventure",
    "Drama",
    "Fantasy"
   ],
   "countries": [
    "New Zealand",
    "United States"
   ],
   "synopsis": "The Lord of the Rings: The Fellowship of the Ring is a 2001 epic fantasy film directed by Peter Jackson from a screenplay by Fran Walsh, Philippa Boyens, and Jackson. It is based on J. R. R. Tolkien's 1954 The Fellowship of the Ring, the first volume of the novel The Lord of the Rings. The film is the first instalment in the Lord of the Rings trilogy.",
   "votes": 2252463
  },
  {
   "id": 148687,
   "kind": "film",
   "title": "The Lord of the Rings: The Return of the King",
   "year": 2003,
   "runtime": 201,
   "rating": 9.0,
   "directors": [
    "Peter Jackson"
   ],
   "cast": [
    "Elijah Wood",
    "Viggo Mortensen",
    "Ian McKellen",
    "Orlando Bloom",
    "Noel Appleby",
    "Ali Astin"
   ],
   "genres": [
    "Adventure",
    "Drama",
    "Fantasy"
   ],
   "countries": [
    "New Zealand",
    "United States"
   ],
   "synopsis": "The Lord of the Rings: The Return of the King is a 2003 epic fantasy film directed by Peter Jackson from a screenplay he wrote with Fran Walsh and Philippa Boyens. It is based on 1955's The Return of the King, the third volume of the novel The Lord of the Rings by J. R. R. Tolkien. The sequel to 2002's  The Lord of the Rings: The Two Towers, the film is the final instalment in the Lord of the Rings trilogy.",
   "votes": 2208008
  },
  {
   "id": 108735,
   "kind": "film",
   "title": "Seven",
   "year": 1995,
   "runtime": 127,
   "rating": 8.6,
   "directors": [
    "David Fincher"
   ],
   "cast": [
    "Morgan Freeman",
    "Brad Pitt",
    "Kevin Spacey",
    "Andrew Kevin Walker",
    "Daniel Zacapa",
    "Gwyneth Paltrow"
   ],
   "genres": [
    "Crime",
    "Drama",
    "Mystery"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Seven (often stylized as Se7en) is a 1995 American crime thriller film directed by David Fincher and written by Andrew Kevin Walker. It stars Brad Pitt and Morgan Freeman, with Gwyneth Paltrow and John C. McGinley in supporting roles.",
   "votes": 2077634
  },
  {
   "id": 786398,
   "kind": "film",
   "title": "The Dark Knight Rises",
   "year": 2012,
   "runtime": 164,
   "rating": 8.4,
   "directors": [
    "Christopher Nolan"
   ],
   "cast": [
    "Christian Bale",
    "Tom Hardy",
    "Anne Hathaway",
    "Gary Oldman",
    "Joseph Gordon-Levitt",
    "Marion Cotillard"
   ],
   "genres": [
    "Crime",
    "Thriller"
   ],
   "countries": [
    "United Kingdom",
    "United States"
   ],
   "synopsis": "The Dark Knight Rises is a 2012 superhero film based on the DC Comics character Batman. Directed by Christopher Nolan, who co-wrote the screenplay with his brother Jonathan, and the story with David S. Goyer, it is the final installment in Nolan's The Dark Knight trilogy, and the sequel to The Dark Knight (2008).",
   "votes": 2038697
  },
  {
   "id": 148688,
   "kind": "film",
   "title": "The Lord of the Rings: The Two Towers",
   "year": 2002,
   "runtime": 179,
   "rating": 8.8,
   "directors": [
    "Peter Jackson"
   ],
   "cast": [
    "Elijah Wood",
    "Ian McKellen",
    "Viggo Mortensen",
    "Orlando Bloom",
    "Bruce Allpress",
    "Sean Astin"
   ],
   "genres": [
    "Adventure",
    "Drama",
    "Fantasy"
   ],
   "countries": [
    "New Zealand",
    "United States"
   ],
   "synopsis": "The Lord of the Rings: The Two Towers is a 2002 epic fantasy film directed by Peter Jackson from a screenplay by Fran Walsh, Philippa Boyens, Stephen Sinclair, and Jackson, based on 1954's The Two Towers, the second volume of the novel The Lord of the Rings by J. R. R. Tolkien. The sequel to 2001's The Lord of the Rings: The Fellowship of the Ring, the film is the second instalment in the Lord of the Rings trilogy.",
   "votes": 1997101
  }
 ],
 "new": [
  {
   "id": 660116,
   "kind": "film",
   "title": "Project Hail Mary",
   "year": 2026,
   "runtime": 156,
   "rating": 8.2,
   "directors": [
    "Phil Lord",
    "Christopher Miller"
   ],
   "cast": [
    "Ryan Gosling",
    "Sandra Hüller",
    "James Ortiz",
    "Lionel Boyce",
    "Milana Vayntrub",
    "Ken Leung"
   ],
   "genres": [
    "Adventure",
    "Comedy",
    "Drama"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Project Hail Mary is a 2026 American science fiction film produced and directed by Phil Lord and Christopher Miller and written by Drew Goddard, based on the 2021 novel of the same name by Andy Weir. It stars Ryan Gosling, who also produced the film, as Ryland Grace, and Sandra Hüller, James Ortiz, and Lionel Boyce play supporting roles.",
   "votes": 602471
  },
  {
   "id": 1761691,
   "kind": "film",
   "title": "The Odyssey",
   "year": 2026,
   "runtime": 172,
   "rating": 8.4,
   "directors": [
    "Christopher Nolan"
   ],
   "cast": [
    "Matt Damon",
    "Tom Holland",
    "Anne Hathaway",
    "Robert Pattinson",
    "Travis Scott",
    "Corey Hawkins"
   ],
   "genres": [
    "Action",
    "Adventure",
    "Fantasy"
   ],
   "countries": [
    "United Kingdom",
    "United States"
   ],
   "synopsis": "The Odyssey is a 2026 epic action fantasy film written and directed by Christopher Nolan, who produced it with his wife Emma Thomas. An adaptation of Homer's ancient Greek epic poem the Odyssey, it stars an ensemble cast including Matt Damon, Tom Holland, Anne Hathaway, Robert Pattinson, Lupita Nyong'o, Samantha Morton, Zendaya, and Charlize Theron.",
   "votes": 566637
  },
  {
   "id": 1290344,
   "kind": "film",
   "title": "Spider-Man: Brand New Day",
   "year": 2026,
   "runtime": 145,
   "rating": 7.9,
   "directors": [
    "Destin Daniel Cretton"
   ],
   "cast": [
    "Tom Holland",
    "Tom Holland",
    "Zendaya",
    "Mark Ruffalo",
    "Mark Ruffalo",
    "Jon Bernthal"
   ],
   "genres": [
    "Action",
    "Adventure",
    "Sci-Fi"
   ],
   "countries": [
    "Canada",
    "Germany",
    "United Kingdom",
    "United States"
   ],
   "synopsis": "Spider-Man: Brand New Day is a 2026 American superhero film based on the Marvel Comics character Spider-Man. Produced by Columbia Pictures, Marvel Studios, and Pascal Pictures, and distributed by Sony Pictures Releasing, it is the 38th film in the Marvel Cinematic Universe (MCU) and the fourth film in the MCU Spider-Man film series following Spider-Man: No Way Home (2021).",
   "votes": 386267
  },
  {
   "id": 1423065,
   "kind": "film",
   "title": "Backrooms",
   "year": 2026,
   "runtime": 126,
   "rating": 6.7,
   "directors": [
    "Kane Parsons"
   ],
   "cast": [
    "Chiwetel Ejiofor",
    "Renate Reinsve",
    "Mark Duplass",
    "Finn Bennett",
    "Lukita Maxwell",
    "Avan Jogia"
   ],
   "genres": [
    "Horror",
    "Sci-Fi",
    "Thriller"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Backrooms is a 2026 American science fiction psychological horror film directed and co-scored by Kane Parsons (in his feature directorial debut), and written by Will Soodik. It is based on Parsons's web series which was inspired by the \"Backrooms\" creepypasta.",
   "votes": 251171
  },
  {
   "id": 604283,
   "kind": "film",
   "title": "Michael",
   "year": 2026,
   "runtime": 127,
   "rating": 7.3,
   "directors": [
    "Antoine Fuqua"
   ],
   "cast": [
    "Jaafar Jackson",
    "Nia Long",
    "Colman Domingo",
    "Juliano Valdi",
    "Jayden Harville",
    "Jaylen Lyndon Hunter"
   ],
   "genres": [
    "Biography",
    "Drama",
    "History"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Michael is a 2026 biographical film directed by Antoine Fuqua and written by John Logan. It follows the early life of the American singer Michael Jackson, from his time with the Jackson 5 in the 1960s to the Bad World Tour in the late 1980s. Jackson is portrayed by his nephew Jaafar Jackson and as a child by Juliano Valdi, both in their film debuts.",
   "votes": 199222
  },
  {
   "id": 938359,
   "kind": "film",
   "title": "Disclosure Day",
   "year": 2026,
   "runtime": 145,
   "rating": 6.4,
   "directors": [
    "Steven Spielberg"
   ],
   "cast": [
    "Emily Blunt",
    "Josh O'Connor",
    "Colin Firth",
    "Eve Hewson",
    "Colman Domingo",
    "Wyatt Russell"
   ],
   "genres": [
    "Action",
    "Drama",
    "Mystery"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Disclosure Day is a 2026 American science fiction thriller film directed and produced by Steven Spielberg from a screenplay by David Koepp, based on a story by Spielberg. The film stars an ensemble cast, including Emily Blunt, Josh O'Connor, Colin Firth, Eve Hewson, and Colman Domingo.",
   "votes": 184347
  },
  {
   "id": 1829028,
   "kind": "film",
   "title": "Resident Evil",
   "year": 2026,
   "runtime": 90,
   "rating": 7.4,
   "directors": [
    "Zach Cregger"
   ],
   "cast": [
    "Austin Abrams",
    "Paul Walter Hauser",
    "Zach Cherry",
    "Kali Reis",
    "Johnno Wilson",
    "Devon Stewart"
   ],
   "genres": [
    "Action",
    "Horror",
    "Sci-Fi"
   ],
   "countries": [
    "France",
    "Germany",
    "United States"
   ],
   "synopsis": "Resident Evil is an upcoming horror film directed by Zach Cregger and written by Cregger and Shay Hatten. It is the second reboot and eighth film overall in the Resident Evil film series, based on Capcom's Resident Evil video game franchise.",
   "votes": 163995
  },
  {
   "id": 2559956,
   "kind": "film",
   "title": "Send Help",
   "year": 2026,
   "runtime": 113,
   "rating": 6.7,
   "directors": [
    "Sam Raimi"
   ],
   "cast": [
    "Rachel McAdams",
    "Dylan O'Brien",
    "Edyll",
    "Dennis Haysbert",
    "Xavier Samuel",
    "Chris Pang"
   ],
   "genres": [
    "Adventure",
    "Horror",
    "Thriller"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Send Help is a 2026 American survival horror film directed and co-produced by Sam Raimi and written by Damian Shannon and Mark Swift.",
   "votes": 163963
  },
  {
   "id": 1702107,
   "kind": "film",
   "title": "The Rip",
   "year": 2026,
   "runtime": 113,
   "rating": 6.7,
   "directors": [
    "Joe Carnahan"
   ],
   "cast": [
    "Matt Damon",
    "Ben Affleck",
    "Steven Yeun",
    "Teyana Taylor",
    "Catalina Sandino Moreno",
    "Sasha Calle"
   ],
   "genres": [
    "Action",
    "Crime",
    "Drama"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "The Rip is a 2026 American action thriller film written and directed by Joe Carnahan, who developed the story with Michael McGrale. The film stars Matt Damon and Ben Affleck as police officers in the Miami-Dade Police Department narcotics unit. It also stars Steven Yeun, Teyana Taylor, Sasha Calle, Catalina Sandino Moreno, Scott Adkins, and Kyle Chandler.",
   "votes": 151262
  },
  {
   "id": 1726003,
   "kind": "film",
   "title": "The Drama",
   "year": 2026,
   "runtime": 105,
   "rating": 7.1,
   "directors": [
    "Kristoffer Borgli"
   ],
   "cast": [
    "Zendaya",
    "Robert Pattinson",
    "Alana Haim",
    "Mamoudou Athie",
    "Hailey Gates",
    "Sydney Lemmon"
   ],
   "genres": [
    "Comedy",
    "Drama",
    "Romance"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "The Drama is a 2026 American romantic dark comedy film written and directed by Kristoffer Borgli. It stars Zendaya and Robert Pattinson as a happily engaged couple whose relationship is tested by an unexpected revelation the week before their wedding.\nThe Drama premiered on March 17, 2026, in Los Angeles and was released in the United States by A24 on April 3.",
   "votes": 144195
  },
  {
   "id": 1668263,
   "kind": "film",
   "title": "28 Years Later: The Bone Temple",
   "year": 2026,
   "runtime": 109,
   "rating": 7.2,
   "directors": [
    "Nia DaCosta"
   ],
   "cast": [
    "Jack O'Connell",
    "Alfie Williams",
    "Connor Newall",
    "Erin Kellyman",
    "Maura Bird",
    "Ghazi Al Ruffai"
   ],
   "genres": [
    "Horror",
    "Sci-Fi",
    "Thriller"
   ],
   "countries": [
    "United Kingdom",
    "United States"
   ],
   "synopsis": "28 Years Later: The Bone Temple is a 2026 post-apocalyptic horror film directed by Nia DaCosta and written by Alex Garland. It is the direct sequel to 28 Years Later (2025) and the fourth instalment in the 28 Days Later film series. It stars Ralph Fiennes, Jack O'Connell, Alfie Williams, Erin Kellyman, and Chi Lewis-Parry.",
   "votes": 136079
  },
  {
   "id": 367583,
   "kind": "film",
   "title": "Masters of the Universe",
   "year": 2026,
   "runtime": 140,
   "rating": 6.4,
   "directors": [
    "Travis Knight"
   ],
   "cast": [
    "Nicholas Galitzine",
    "Nicholas Galitzine",
    "Camila Mendes",
    "Idris Elba",
    "Jared Leto",
    "Jóhannes Haukur Jóhannesson"
   ],
   "genres": [
    "Action",
    "Adventure",
    "Fantasy"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Masters of the Universe (also known as He-Man and the Masters of the Universe in some territories) is a 2026 American sword-and-sorcery film based on the eponymous media franchise by Mattel. It is the second live-action film adaptation, the 1987 film was the first. It was directed by Travis Knight and written by Chris Butler, Aaron Nee, Adam Nee, and David Callaham.",
   "votes": 133880
  }
 ],
 "deep": [
  {
   "id": 220923,
   "kind": "film",
   "title": "The Chaos Class",
   "year": 1975,
   "runtime": 85,
   "rating": 9.1,
   "directors": [
    "Ertem Eğilmez"
   ],
   "cast": [
    "Münir Özkul",
    "Tarık Akan",
    "Halit Akçatepe",
    "Kemal Sunal",
    "Adile Naşit",
    "Sıtkı Akçatepe"
   ],
   "genres": [
    "Comedy"
   ],
   "countries": [
    "Turkey"
   ],
   "synopsis": "Hababam Sınıfı (The Chaos Class) is a 1975 Turkish comedy film, directed by Ertem Eğilmez based on a novel by Rıfat Ilgaz, featuring an ensemble cast including Kemal Sunal, Tarık Akan and Münir Özkul that tells the adventures of a private school class students who are challenged by the arrival of a new headmaster.",
   "votes": 46992
  },
  {
   "id": 227244,
   "kind": "anime_film",
   "title": "Ramayana: The Legend of Prince Rama",
   "year": 1993,
   "runtime": 135,
   "rating": 9.1,
   "directors": [
    "Ram Mohan",
    "Yûgô Sakô"
   ],
   "cast": [
    "Arun Govil",
    "Namrata Sawhney",
    "Shatrughan Sinha",
    "Jinder Walia",
    "Amrish Puri",
    "Mishal Varma"
   ],
   "genres": [
    "Action",
    "Adventure",
    "Animation"
   ],
   "countries": [
    "India",
    "Japan"
   ],
   "synopsis": "Ramayana: The Legend of Prince Rama is a 1993 anime film co-produced by Japan and India. Directed and produced by Yugo Sako, it is an adaptation of the Indian epic Ramayana. The film was directed by Koichi Sasaki, Ram Mohan, and Yugo Sako with music composed by Vanraj Bhatia. The film was first released in India at the 24th International Film Festival of India.",
   "votes": 18623
  },
  {
   "id": 222113,
   "kind": "film",
   "title": "Tosun Pasha",
   "year": 1976,
   "runtime": 90,
   "rating": 8.8,
   "directors": [
    "Kartal Tibet"
   ],
   "cast": [
    "Kemal Sunal",
    "Kemal Sunal",
    "Müjde Ar",
    "Adile Naşit",
    "Şener Şen",
    "Aysen Gruda"
   ],
   "genres": [
    "Comedy",
    "History"
   ],
   "countries": [
    "Turkey"
   ],
   "synopsis": "Tosun Paşa is a 1976 Turkish comedy film, directed by Kartal Tibet and written by Yavuz Turgul. It starred Kemal Sunal, in his trademark character role of Şaban, as a butler who poses as the governor-general of Ottoman-ruled Egypt in an attempt to settle a dispute between two noble families over a lucrative parcel of land called The Green Valley.",
   "votes": 26850
  },
  {
   "id": 222071,
   "kind": "film",
   "title": "The Foster Brothers",
   "year": 1976,
   "runtime": 80,
   "rating": 8.8,
   "directors": [
    "Ertem Eğilmez"
   ],
   "cast": [
    "Kemal Sunal",
    "Şener Şen",
    "Halit Akçatepe",
    "Hale Soygazi",
    "Adile Naşit",
    "Aysen Gruda"
   ],
   "genres": [
    "Comedy",
    "History"
   ],
   "countries": [
    "Turkey"
   ],
   "synopsis": "Süt Kardeşler is a 1976 Turkish comedy film directed by Ertem Eğilmez.",
   "votes": 22975
  },
  {
   "id": 80856,
   "kind": "film",
   "title": "The Marathon Family",
   "year": 1982,
   "runtime": 92,
   "rating": 8.8,
   "directors": [
    "Slobodan Sijan"
   ],
   "cast": [
    "Bogdan Diklic",
    "Danilo Stojković",
    "Pavle Vuisić",
    "Mija Aleksic",
    "Milivoje Tomić",
    "Radislav Lazarevic"
   ],
   "genres": [
    "Comedy",
    "Drama"
   ],
   "countries": [
    "Socialist Federal Republic of Yugoslavia",
    "Yugoslavia"
   ],
   "synopsis": "The Marathon Family (Serbian: Маратонци трче почасни круг / Maratonci trče počasni krug, lit. Marathon Runners Do a Lap of Honour, or often simply Maratonci, lit. The Marathon Runners) is a 1982 Yugoslav black comedy film written by Dušan Kovačević and directed by Serbian director Slobodan Šijan.",
   "votes": 18409
  },
  {
   "id": 84422,
   "kind": "film",
   "title": "Stop Making Sense",
   "year": 1984,
   "runtime": 88,
   "rating": 8.7,
   "directors": [
    "Jonathan Demme"
   ],
   "cast": [
    "David Byrne",
    "Bernie Worrell",
    "Alex Weir",
    "Steven Scales",
    "Lynn Mabry",
    "Ednah Holt"
   ],
   "genres": [
    "Documentary",
    "Music"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Stop Making Sense is a 1984 American concert film featuring a live performance by the American rock band Talking Heads. The film was directed by Jonathan Demme and executive produced by Gary Kurfirst, the band’s longtime manager. The film was shot over four nights in December 1983 at Hollywood's Pantages Theatre while Talking Heads were on tour promoting their fifth studio album, Speaking in Tongues (1983).",
   "votes": 24769
  },
  {
   "id": 220926,
   "kind": "film",
   "title": "The Chaos Class Is Waking Up",
   "year": 1976,
   "runtime": 94,
   "rating": 8.7,
   "directors": [
    "Ertem Eğilmez"
   ],
   "cast": [
    "Münir Özkul",
    "Kemal Sunal",
    "Halit Akçatepe",
    "Adile Naşit",
    "Şevket Altuğ",
    "Şener Şen"
   ],
   "genres": [
    "Comedy"
   ],
   "countries": [
    "Turkey"
   ],
   "votes": 22803
  },
  {
   "id": 221923,
   "kind": "film",
   "title": "Saban, Son of Saban",
   "year": 1977,
   "runtime": 90,
   "rating": 8.7,
   "directors": [
    "Ertem Eğilmez"
   ],
   "cast": [
    "Kemal Sunal",
    "Halit Akçatepe",
    "Şener Şen",
    "Adile Naşit",
    "Aysen Gruda",
    "Şevket Altuğ"
   ],
   "genres": [
    "Comedy",
    "History"
   ],
   "countries": [
    "Turkey"
   ],
   "synopsis": "Şaban, Son of Şaban (Turkish: Şaban Oğlu Şaban) is a 1977 Turkish comedy film directed by Ertem Eğilmez.",
   "votes": 20368
  },
  {
   "id": 73496,
   "kind": "film",
   "title": "Who's Singin' Over There?",
   "year": 1980,
   "runtime": 86,
   "rating": 8.7,
   "directors": [
    "Slobodan Sijan"
   ],
   "cast": [
    "Pavle Vuisić",
    "Dragan Nikolić",
    "Danilo Stojković",
    "Aleksandar Bercek",
    "Neda Arnerić",
    "Milivoje Tomić"
   ],
   "genres": [
    "Adventure",
    "Comedy",
    "Drama"
   ],
   "countries": [
    "Socialist Federal Republic of Yugoslavia",
    "Yugoslavia"
   ],
   "synopsis": "Who's Singin' Over There? (Serbo-Croatian: Ko to tamo peva) is a 1980 Yugoslav film written by Dušan Kovačević and directed by Slobodan Šijan. It is a dark comedy and features an ensemble cast.",
   "votes": 18191
  },
  {
   "id": 318886,
   "kind": "film",
   "title": "Anbe Sivam",
   "year": 2003,
   "runtime": 160,
   "rating": 8.6,
   "directors": [
    "Sundar C."
   ],
   "cast": [
    "Kamal Haasan",
    "Madhavan",
    "Kiran Rathod",
    "Nassar",
    "Santhana Bharathi",
    "Uma Riyaz Khan"
   ],
   "genres": [
    "Adventure",
    "Comedy",
    "Drama"
   ],
   "countries": [
    "India"
   ],
   "synopsis": "Anbe Sivam (transl. Love Is God) is a 2003 Indian Tamil-language slice-of-life drama film directed by Sundar C and produced by Lakshmi Movie Makers. The film was written by Kamal Haasan, and Madhan provided the dialogues. Anbe Sivam stars Haasan, Madhavan and Kiran Rathod, with Nassar, Santhana Bharathi, Seema and Uma Riyaz Khan playing supporting characters.",
   "votes": 28834
  },
  {
   "id": 89421,
   "kind": "film",
   "title": "Nayakan",
   "year": 1987,
   "runtime": 145,
   "rating": 8.6,
   "directors": [
    "Mani Ratnam"
   ],
   "cast": [
    "Kamal Haasan",
    "Saranya Ponvannan",
    "Delhi Ganesh",
    "Janakaraj",
    "Karthika",
    "Nassar"
   ],
   "genres": [
    "Crime",
    "Drama"
   ],
   "countries": [
    "India"
   ],
   "synopsis": "Nayakan ( transl. The Central Figure) is a 1987 Indian Tamil-language epic crime drama film written and directed by Mani Ratnam. Produced by Muktha Srinivasan, the film stars Kamal Haasan and Saranya (in her feature debut) in the lead, with Janagaraj, Karthika, Vijayan, M. V. Vasudeva Rao, Delhi Ganesh, Nizhalgal Ravi, Nassar and Tara in supporting roles.",
   "votes": 28440
  },
  {
   "id": 237141,
   "kind": "film",
   "title": "A Dog's Will",
   "year": 2000,
   "runtime": 104,
   "rating": 8.6,
   "directors": [
    "Guel Arraes"
   ],
   "cast": [
    "Matheus Nachtergaele",
    "Selton Mello",
    "Rogério Cardoso",
    "Denise Fraga",
    "Diogo Vilela",
    "Luís Melo"
   ],
   "genres": [
    "Comedy",
    "Drama",
    "Fantasy"
   ],
   "countries": [
    "Brazil"
   ],
   "synopsis": "A Dog's Will (Portuguese: O Auto da Compadecida, lit. 'The Compassionate Woman's Play', the woman being the Virgin Mary) is a 2000 Brazilian fantasy comedy film directed by Guel Arraes, who co-wrote the screenplay with Adriana Falcão and João Falcão. It is based on a similarly named play by Ariano Suassuna, with elements of some other of Suassuna's plays, The Ghost and the Sow and Torture of a Heart.",
   "votes": 22344
  }
 ],
 "korea": [
  {
   "id": 2443308,
   "kind": "film",
   "title": "Parasite",
   "year": 2019,
   "runtime": 132,
   "rating": 8.5,
   "directors": [
    "Bong Joon Ho"
   ],
   "cast": [
    "Song Kang-ho",
    "Lee Sun-kyun",
    "Cho Yeo-jeong",
    "Choi Woo-sik",
    "Park So-dam",
    "Lee Jeong-eun"
   ],
   "genres": [
    "Drama",
    "Thriller"
   ],
   "countries": [
    "South Korea"
   ],
   "synopsis": "Parasite (Korean: 기생충) is a 2019 South Korean black comedy thriller film directed by Bong Joon Ho, who co-wrote the screenplay with Han Jin-won. It stars Song Kang-ho, Lee Sun-kyun, Cho Yeo-jeong, Choi Woo-shik, Park So-dam, Jang Hye-jin, Park Myung-hoon, and Lee Jung-eun. The film follows a poor family who infiltrate the home and life of a wealthy family.\nThe script is based on a play Bong wrote in 2013.",
   "votes": 1209164
  },
  {
   "id": 316296,
   "kind": "film",
   "title": "Oldboy",
   "year": 2003,
   "runtime": 120,
   "rating": 8.3,
   "directors": [
    "Park Chan-wook"
   ],
   "cast": [
    "Choi Min-sik",
    "Yoo Ji-tae",
    "Kang Hye-jeong",
    "Kim Byeong-Ok",
    "Ji Dae-han",
    "Oh Dal-su"
   ],
   "genres": [
    "Action",
    "Drama",
    "Mystery"
   ],
   "countries": [
    "Japan",
    "South Korea"
   ],
   "synopsis": "Oldboy (Korean: 올드보이) is a 2003 South Korean action thriller film directed and co-written by Park Chan-wook. A loose adaptation of the Japanese manga Old Boy by Garon Tsuchiya and Nobuaki Minegishi, the film follows Oh Dae-su (Choi Min-sik), who is imprisoned for 15 years without knowing the identity of his captor or his captor's motives.",
   "votes": 738681
  },
  {
   "id": 1072253,
   "kind": "film",
   "title": "Snowpiercer",
   "year": 2013,
   "runtime": 126,
   "rating": 7.1,
   "directors": [
    "Bong Joon Ho"
   ],
   "cast": [
    "Chris Evans",
    "Jamie Bell",
    "Tilda Swinton",
    "Ed Harris",
    "Song Kang-ho",
    "John Hurt"
   ],
   "genres": [
    "Action",
    "Drama",
    "Sci-Fi"
   ],
   "countries": [
    "Czech Republic",
    "France",
    "South Korea",
    "United States"
   ],
   "synopsis": "Snowpiercer (Korean: 설국열차; Hanja: 雪國列車; RR: Seolgungnyeolcha) is a 2013 post-apocalyptic action thriller film based on the French climate fiction graphic novel Le Transperceneige by Jacques Lob, Benjamin Legrand and Jean-Marc Rochette. The film was directed by Bong Joon Ho and written by Bong and Kelly Masterson.",
   "votes": 427578
  },
  {
   "id": 2330730,
   "kind": "film",
   "title": "Train to Busan",
   "year": 2016,
   "runtime": 118,
   "rating": 7.6,
   "directors": [
    "Yeon Sang-ho"
   ],
   "cast": [
    "Gong Yoo",
    "Jung Yu-mi",
    "Ma Dong-seok",
    "Kim Su-an",
    "Kim Eui-sung",
    "Choi Woo-sik"
   ],
   "genres": [
    "Action",
    "Horror",
    "Thriller"
   ],
   "countries": [
    "South Korea"
   ],
   "synopsis": "Train to Busan (Korean: 부산행) is a 2016 South Korean action horror film directed by Yeon Sang-ho and written by Park Joo-suk. It stars Gong Yoo, Jung Yu-mi, Ma Dong-seok, Kim Su-an, Choi Woo-shik, Ahn So-hee, and Kim Eui-sung.",
   "votes": 319069
  },
  {
   "id": 307165,
   "kind": "film",
   "title": "Memories of Murder",
   "year": 2003,
   "runtime": 131,
   "rating": 8.1,
   "directors": [
    "Bong Joon Ho"
   ],
   "cast": [
    "Song Kang-ho",
    "Kim Sang-kyung",
    "Kim Roe-ha",
    "Song Jae-ho",
    "Byun Hee-Bong",
    "Ko Seo-hie"
   ],
   "genres": [
    "Crime",
    "Drama",
    "Mystery"
   ],
   "countries": [
    "South Korea"
   ],
   "synopsis": "Memories of Murder (Korean: 살인의 추억) is a 2003 South Korean neo-noir crime thriller film directed by Bong Joon Ho, from a screenplay by Bong and Shim Sung-bo, and based on the 1996 play Come to See Me by Kim Kwang-lim. It stars Song Kang-ho and Kim Sang-kyung.",
   "votes": 278890
  },
  {
   "id": 683276,
   "kind": "film",
   "title": "Mickey 17",
   "year": 2025,
   "runtime": 137,
   "rating": 6.7,
   "directors": [
    "Bong Joon Ho"
   ],
   "cast": [
    "Robert Pattinson",
    "Steven Yeun",
    "Michael Monroe",
    "Patsy Ferran",
    "Cameron Britton",
    "Christian Patterson"
   ],
   "genres": [
    "Adventure",
    "Comedy",
    "Fantasy"
   ],
   "countries": [
    "South Korea",
    "United States"
   ],
   "synopsis": "Mickey 17 is a 2025 science fiction black comedy film written, produced, and directed by Bong Joon Ho, based on the 2022 novel Mickey7 by Edward Ashton. The film stars Robert Pattinson in the title role, alongside Naomi Ackie, Steven Yeun, Patsy Ferran, Cameron Britton, Daniel Henshall, Stephen Park, Anamaria Vartolomei, Toni Collette, and Mark Ruffalo.",
   "votes": 271653
  },
  {
   "id": 683390,
   "kind": "film",
   "title": "Bugonia",
   "year": 2025,
   "runtime": 118,
   "rating": 7.4,
   "directors": [
    "Yorgos Lanthimos"
   ],
   "cast": [
    "Emma Stone",
    "Jesse Plemons",
    "Aidan Delbis",
    "Stavros Halkias",
    "J. Carmen Galindez Barrera",
    "J. Carmen Galindez Barrera"
   ],
   "genres": [
    "Comedy",
    "Crime",
    "Sci-Fi"
   ],
   "countries": [
    "Ireland",
    "South Korea",
    "United States"
   ],
   "synopsis": "Bugonia is a 2025 dark comedy film directed by Yorgos Lanthimos and written by Will Tracy. An English-language remake of the 2003 South Korean film Save the Green Planet! by Jang Joon-hwan, the film follows two young men who kidnap a powerful CEO, suspecting that she is secretly an alien who wants to destroy Earth. The film stars Emma Stone, Jesse Plemons, Aidan Delbis, Stavros Halkias, and Alicia Silverstone.",
   "votes": 234532
  },
  {
   "id": 2056587,
   "kind": "film",
   "title": "The Handmaiden",
   "year": 2016,
   "runtime": 145,
   "rating": 8.1,
   "directors": [
    "Park Chan-wook"
   ],
   "cast": [
    "Kim Min-hee",
    "Ha Jung-woo",
    "Cho Jin-woong",
    "Moon So-ri",
    "Kim Tae-ri",
    "Lee Yong-nyeo"
   ],
   "genres": [
    "Drama",
    "Romance",
    "Thriller"
   ],
   "countries": [
    "South Korea"
   ],
   "synopsis": "The Handmaiden (Korean: 아가씨; RR: Agassi; lit. 'Lady') is a 2016 South Korean erotic historical psychological thriller film directed, co-written and co-produced by Park Chan-Wook and starring Kim Min-hee, Kim Tae-ri, Ha Jung-woo and Cho Jin-woong.",
   "votes": 210315
  },
  {
   "id": 1013348,
   "kind": "film",
   "title": "I Saw the Devil",
   "year": 2010,
   "runtime": 144,
   "rating": 7.8,
   "directors": [
    "Kim Jee-woon"
   ],
   "cast": [
    "Lee Byung-hun",
    "Lee Byung-hun",
    "Choi Min-sik",
    "Jeon Gook-hwan",
    "Chun Ho-jin",
    "San-ha Oh"
   ],
   "genres": [
    "Action",
    "Thriller"
   ],
   "countries": [
    "South Korea"
   ],
   "synopsis": "I Saw the Devil (Korean: 악마를 보았다) is a 2010 South Korean action thriller film directed by Kim Jee-woon and written by Park Hoon-jung.",
   "votes": 170285
  },
  {
   "id": 400556,
   "kind": "film",
   "title": "The Host",
   "year": 2006,
   "runtime": 120,
   "rating": 7.1,
   "directors": [
    "Bong Joon Ho"
   ],
   "cast": [
    "Song Kang-ho",
    "Byun Hee-Bong",
    "Park Hae-il",
    "Bae Doona",
    "Ko Asung",
    "Oh Dal-su"
   ],
   "genres": [
    "Drama",
    "Horror",
    "Sci-Fi"
   ],
   "countries": [
    "South Korea"
   ],
   "synopsis": "The Host  is a 2006 monster film directed and co-written by Bong Joon Ho. It stars Song Kang-ho as food stand vendor Park Gang-du whose daughter Hyun-seo (Go Ah-sung) is kidnapped by a creature dwelling around the Han River in Seoul.",
   "votes": 145583
  },
  {
   "id": 2043633,
   "kind": "film",
   "title": "Okja",
   "year": 2017,
   "runtime": 120,
   "rating": 7.3,
   "directors": [
    "Bong Joon Ho"
   ],
   "cast": [
    "Tilda Swinton",
    "Tilda Swinton",
    "Paul Dano",
    "Ahn Seo-hyun",
    "Jake Gyllenhaal",
    "Byun Hee-Bong"
   ],
   "genres": [
    "Action",
    "Adventure",
    "Drama"
   ],
   "countries": [
    "South Korea",
    "United States"
   ],
   "synopsis": "Okja (Korean: 옥자; pronounced [ok̚.tɕ͈a]) is a 2017 science fiction action-adventure film directed by Bong Joon Ho with a screenplay by Bong and Jon Ronson from a story by Bong. The film is about a teenage girl who raised a genetically modified \"super pig\" (the titular Okja).",
   "votes": 143963
  },
  {
   "id": 2278187,
   "kind": "film",
   "title": "The Wailing",
   "year": 2016,
   "runtime": 156,
   "rating": 7.4,
   "directors": [
    "Na Hong-jin"
   ],
   "cast": [
    "Jun Kunimura",
    "Hwang Jung-min",
    "Kwak Do-won",
    "Chun Woo-hee",
    "Kim Hwan-hee",
    "Heo Jin"
   ],
   "genres": [
    "Drama",
    "Horror"
   ],
   "countries": [
    "South Korea"
   ],
   "synopsis": "The Wailing (Korean: 곡성; RR: Gokseong) is a 2016 South Korean horror film written and directed by Na Hong-jin and starring Kwak Do-won, Hwang Jung-min and Chun Woo-hee. The film centers on a policeman who investigates a series of mysterious killings and illnesses in a remote Korean village in order to save his daughter. The film was both a commercial and critical success.",
   "votes": 104539
  }
 ],
 "series": [
  {
   "id": 461689,
   "kind": "series",
   "title": "Breaking Bad",
   "year": 2008,
   "runtime": 48,
   "rating": 9.5,
   "cast": [
    "Bryan Cranston",
    "Aaron Paul",
    "Anna Gunn",
    "Betsy Brandt",
    "Dean Norris",
    "RJ Mitte"
   ],
   "genres": [
    "Crime",
    "Drama",
    "Thriller"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Breaking Bad is an American neo-Western crime drama television series created by Vince Gilligan for AMC.",
   "votes": 2705323
  },
  {
   "id": 469020,
   "kind": "series",
   "title": "Game of Thrones",
   "year": 2011,
   "runtime": 60,
   "rating": 9.2,
   "cast": [
    "Emilia Clarke",
    "Peter Dinklage",
    "Kit Harington",
    "Lena Headey",
    "Sophie Turner",
    "Maisie Williams"
   ],
   "genres": [
    "Drama",
    "Fantasy"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Game of Thrones is an American fantasy drama television series created by David Benioff and D. B. Weiss for HBO. It is the first adaptation of A Song of Ice and Fire, a series of high fantasy novels by George R. R. Martin, and the first in what would become the Game of Thrones franchise.",
   "votes": 2684536
  },
  {
   "id": 2207108,
   "kind": "series",
   "title": "Stranger Things",
   "year": 2016,
   "runtime": 60,
   "rating": 8.6,
   "cast": [
    "Millie Bobby Brown",
    "Millie Bobby Brown",
    "Finn Wolfhard",
    "Winona Ryder",
    "David Harbour",
    "Natalia Dyer"
   ],
   "genres": [
    "Drama",
    "Fantasy",
    "Horror"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Stranger Things is an American television series created by the Duffer Brothers for Netflix. Produced by Monkey Massacre Productions and 21 Laps Entertainment, the first season was released on Netflix on July 15, 2016. The second and third seasons followed in October 2017 and July 2019, respectively, and the fourth season was released in two volumes in May and July 2022.",
   "votes": 1755131
  },
  {
   "id": 953070,
   "kind": "series",
   "title": "The Walking Dead",
   "year": 2010,
   "runtime": 45,
   "rating": 8.1,
   "cast": [
    "Andrew Lincoln",
    "Andrew Lincoln",
    "Norman Reedus",
    "Melissa McBride",
    "Lauren Cohan",
    "Lauren Cohan"
   ],
   "genres": [
    "Drama",
    "Horror",
    "Thriller"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "The Walking Dead (TWD) is an American post-apocalyptic horror drama television series developed by Frank Darabont, based on the comic book series of the same name by Robert Kirkman, Tony Moore, and Charlie Adlard. Together, the show and the comic book series form the core of The Walking Dead franchise.",
   "votes": 1222416
  },
  {
   "id": 103467,
   "kind": "series",
   "title": "Friends",
   "year": 1994,
   "runtime": 22,
   "rating": 8.8,
   "cast": [
    "Jennifer Aniston",
    "Courteney Cox",
    "Courteney Cox",
    "Lisa Kudrow",
    "Lisa Kudrow",
    "Matt LeBlanc"
   ],
   "genres": [
    "Comedy",
    "Romance"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Friends is an American television sitcom created by David Crane and Marta Kauffman, which aired on NBC from September 22, 1994, to May 6, 2004, lasting ten seasons. With an ensemble cast starring Jennifer Aniston, Courteney Cox, Lisa Kudrow, Matt LeBlanc, Matthew Perry, and David Schwimmer, the show revolves around six friends in their 20s and early 30s who live in Manhattan, New York City.",
   "votes": 1215140
  },
  {
   "id": 911989,
   "kind": "series",
   "title": "Sherlock",
   "year": 2010,
   "runtime": 90,
   "rating": 9.0,
   "cast": [
    "Benedict Cumberbatch",
    "Martin Freeman",
    "Una Stubbs",
    "Rupert Graves",
    "Rupert Graves",
    "Rupert Graves"
   ],
   "genres": [
    "Crime",
    "Drama",
    "Mystery"
   ],
   "countries": [
    "United Kingdom"
   ],
   "synopsis": "Sherlock is a British mystery crime drama television series based on Sir Arthur Conan Doyle's Sherlock Holmes detective stories. Created by Steven Moffat and Mark Gatiss, the show stars Benedict Cumberbatch as Sherlock Holmes and Martin Freeman as Doctor John Watson. Thirteen episodes were produced, with four three-part series airing from 2010 to 2017 and a special episode that aired on 1 January 2016.",
   "votes": 1105484
  },
  {
   "id": 2501207,
   "kind": "series",
   "title": "Chernobyl",
   "year": 2019,
   "runtime": 60,
   "rating": 9.3,
   "cast": [
    "Jessie Buckley",
    "Jared Harris",
    "Stellan Skarsgård",
    "Adam Nagaitis",
    "Emily Watson",
    "Paul Ritter"
   ],
   "genres": [
    "Drama",
    "History",
    "Thriller"
   ],
   "countries": [
    "United Kingdom",
    "United States"
   ],
   "synopsis": "Chernobyl is a 2019 historical drama television miniseries that revolves around the Chernobyl disaster of 1986 and the cleanup efforts that followed. The series was created and written by Craig Mazin and directed by Johan Renck. It features an ensemble cast led by Jared Harris, Stellan Skarsgård, Emily Watson, and Paul Ritter.",
   "votes": 1076798
  },
  {
   "id": 648923,
   "kind": "series",
   "title": "The Boys",
   "year": 2019,
   "runtime": 60,
   "rating": 8.5,
   "cast": [
    "Karl Urban",
    "Jack Quaid",
    "Antony Starr",
    "Erin Moriarty",
    "Erin Moriarty",
    "Jessie T. Usher"
   ],
   "genres": [
    "Action",
    "Comedy",
    "Crime"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "The Boys is an American satirical superhero streaming television series developed by Eric Kripke for Amazon Prime Video.",
   "votes": 1036295
  },
  {
   "id": 430700,
   "kind": "series",
   "title": "Dexter",
   "year": 2006,
   "runtime": 60,
   "rating": 8.6,
   "cast": [
    "Michael C. Hall",
    "Jennifer Carpenter",
    "David Zayas",
    "David Zayas",
    "David Zayas",
    "James Remar"
   ],
   "genres": [
    "Crime",
    "Drama",
    "Mystery"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Dexter is an American crime television series that initially aired on Showtime from October 1, 2006, to September 22, 2013. Set in Miami, the series centers on Dexter Morgan (Michael C.",
   "votes": 964420
  },
  {
   "id": 460832,
   "kind": "series",
   "title": "The Big Bang Theory",
   "year": 2007,
   "runtime": 22,
   "rating": 8.1,
   "cast": [
    "Johnny Galecki",
    "Jim Parsons",
    "Kaley Cuoco",
    "Kaley Cuoco",
    "Simon Helberg",
    "Kunal Nayyar"
   ],
   "genres": [
    "Comedy",
    "Romance"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "The Big Bang Theory is an American television sitcom created by Chuck Lorre and Bill Prady for CBS.",
   "votes": 950663
  },
  {
   "id": 1588555,
   "kind": "series",
   "title": "Better Call Saul",
   "year": 2015,
   "runtime": 45,
   "rating": 9.0,
   "cast": [
    "Bob Odenkirk",
    "Rhea Seehorn",
    "Jonathan Banks",
    "Patrick Fabian",
    "Michael Mando",
    "Giancarlo Esposito"
   ],
   "genres": [
    "Crime",
    "Drama"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Better Call Saul is an American neo-noir legal crime drama television series created by Vince Gilligan and Peter Gould for AMC. Part of the Breaking Bad franchise, it is a spin-off of Gilligan's previous series, Breaking Bad (2008–2013), to which it serves primarily as a prequel, with some scenes taking place during and after the events of Breaking Bad.",
   "votes": 877498
  },
  {
   "id": 335650,
   "kind": "series",
   "title": "The Office",
   "year": 2005,
   "runtime": 22,
   "rating": 9.0,
   "cast": [
    "Steve Carell",
    "Jenna Fischer",
    "John Krasinski",
    "Rainn Wilson",
    "Leslie David Baker",
    "Brian Baumgartner"
   ],
   "genres": [
    "Comedy"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "The Office is an American mockumentary sitcom television series. It is based on the BBC series The Office created by Ricky Gervais and Stephen Merchant, and adapted for NBC by Greg Daniels. The show depicts the everyday work lives of office employees at the Scranton, Pennsylvania branch of the fictional Dunder Mifflin Paper Company.",
   "votes": 859377
  }
 ],
 "director": [
  {
   "id": 112691,
   "kind": "film",
   "title": "In the Mood for Love",
   "year": 2000,
   "runtime": 98,
   "rating": 8.0,
   "directors": [
    "Wong Kar-Wai"
   ],
   "cast": [
    "Maggie Cheung",
    "Tony Leung Chiu-wai",
    "Ping-Lam Siu",
    "Tung Cho 'Joe' Cheung",
    "Rebecca Pan",
    "Kelly Lai Chen"
   ],
   "genres": [
    "Drama",
    "Romance"
   ],
   "countries": [
    "France",
    "Hong Kong",
    "Thailand"
   ],
   "synopsis": "In the Mood for Love (traditional Chinese: 花樣年華; simplified Chinese: 花样年华; lit. 'Flower-like Years', 'the prime of one's youth') is a 2000 romantic drama film written, directed, and produced by Wong Kar-wai. An international co-production between Hong Kong and France, the film follows a man (Tony Leung) and a woman (Maggie Cheung) in 1962 who discover that their spouses are having an affair.",
   "votes": 192983
  },
  {
   "id": 104084,
   "kind": "film",
   "title": "Chungking Express",
   "year": 1994,
   "runtime": 102,
   "rating": 7.9,
   "directors": [
    "Wong Kar-Wai"
   ],
   "cast": [
    "Brigitte Lin",
    "Takeshi Kaneshiro",
    "Tony Leung Chiu-wai",
    "Faye Wong",
    "Valerie Chow",
    "Piggy Chan"
   ],
   "genres": [
    "Comedy",
    "Crime",
    "Drama"
   ],
   "countries": [
    "Hong Kong"
   ],
   "synopsis": "Chungking Express is a 1994 Hong Kong film, written and directed by Wong Kar-wai. The film consists of two stories told in sequence, each about a different lovesick Hong Kong policeman mulling over his relationship with a woman. The first story stars Takeshi Kaneshiro as a cop obsessed by his breakup with a woman named May and his encounter with a mysterious drug smuggler (Brigitte Lin).",
   "votes": 115137
  },
  {
   "id": 185915,
   "kind": "film",
   "title": "2046",
   "year": 2004,
   "runtime": 129,
   "rating": 7.4,
   "directors": [
    "Wong Kar-Wai"
   ],
   "cast": [
    "Tony Leung Chiu-wai",
    "Ziyi Zhang",
    "Faye Wong",
    "Faye Wong",
    "Gong Li",
    "Takuya Kimura"
   ],
   "genres": [
    "Drama",
    "Romance",
    "Sci-Fi"
   ],
   "countries": [
    "France",
    "Germany",
    "Hong Kong",
    "Italy",
    "People's Republic of China"
   ],
   "synopsis": "2046 is a 2004 romantic drama film written, produced and directed by Wong Kar-wai. An international co-production between Hong Kong, France, Italy, China and Germany, it is a loose sequel to Wong's films Days of Being Wild (1990) and In the Mood for Love (2000). It follows the aftermath of Chow Mo-wan's unconsummated affair with Su Li-zhen in 1960s Hong Kong.",
   "votes": 65231
  },
  {
   "id": 107367,
   "kind": "film",
   "title": "Fallen Angels",
   "year": 1995,
   "runtime": 99,
   "rating": 7.5,
   "directors": [
    "Wong Kar-Wai"
   ],
   "cast": [
    "Leon Lai",
    "Leon Lai",
    "Michelle Reis",
    "Takeshi Kaneshiro",
    "Charlie Yeung",
    "Charlie Yeung"
   ],
   "genres": [
    "Comedy",
    "Crime",
    "Drama"
   ],
   "countries": [
    "Hong Kong"
   ],
   "synopsis": "Fallen Angels is a 1995 Hong Kong neo-noir crime comedy-drama film written and directed by Wong Kar-wai. It features two intertwined storylines—one tells the story of a hitman wishing to leave the criminal underworld (Leon Lai), the eccentric woman he starts a relationship with (Karen Mok), and his agent that remains unnamed throughout the movie (Michele Reis), who is infatuated with him.",
   "votes": 62036
  },
  {
   "id": 429195,
   "kind": "film",
   "title": "My Blueberry Nights",
   "year": 2007,
   "runtime": 95,
   "rating": 6.6,
   "directors": [
    "Wong Kar-Wai"
   ],
   "cast": [
    "Norah Jones",
    "Jude Law",
    "Natalie Portman",
    "Chad R. Davis",
    "Katya Blumenberg",
    "John Malloy"
   ],
   "genres": [
    "Drama",
    "Romance"
   ],
   "countries": [
    "France",
    "Hong Kong",
    "People's Republic of China",
    "United States"
   ],
   "synopsis": "My Blueberry Nights is a 2007 romantic drama film directed by Wong Kar-wai, his first feature in English. The screenplay by Wong and Lawrence Block is based on a Chinese-language short film written and directed by Wong. My Blueberry Nights stars Norah Jones (in her acting debut), Jude Law, David Strathairn, Rachel Weisz, and Natalie Portman.",
   "votes": 59221
  },
  {
   "id": 899367,
   "kind": "film",
   "title": "The Grandmaster",
   "year": 2013,
   "runtime": 130,
   "rating": 6.6,
   "directors": [
    "Wong Kar-Wai"
   ],
   "cast": [
    "Tony Leung Chiu-wai",
    "Ziyi Zhang",
    "Jin Zhang",
    "Chang Chen",
    "Cung Le",
    "Qingxiang Wang"
   ],
   "genres": [
    "Action",
    "Biography",
    "Drama"
   ],
   "countries": [
    "Hong Kong",
    "People's Republic of China"
   ],
   "synopsis": "The Grandmaster (Chinese: 一代宗师, Yi dai zong shi) is a 2013 martial arts drama film based on the life story of the Wing Chun grandmaster Ip Man. The film was directed and written by Wong Kar-wai. A Hong Kong-Chinese co-production, it was released on 8 January 2013 in China, and screened as the opening film at the 63rd Berlin International Film Festival in February 2013.",
   "votes": 39181
  },
  {
   "id": 112826,
   "kind": "film",
   "title": "Happy Together",
   "year": 1997,
   "runtime": 96,
   "rating": 7.6,
   "directors": [
    "Wong Kar-Wai"
   ],
   "cast": [
    "Leslie Cheung",
    "Tony Leung Chiu-wai",
    "Chang Chen",
    "Gregory Dayton",
    "Shirley Kwan"
   ],
   "genres": [
    "Drama",
    "Romance"
   ],
   "countries": [
    "Hong Kong"
   ],
   "synopsis": "Happy Together (Chinese: 春光乍洩) is a 1997 Hong Kong romantic drama film written and directed by Wong Kar-wai and starring Leslie Cheung and Tony Leung Chiu-wai as a turbulent gay couple. The English title is inspired by the Turtles' 1967 song, which is covered by Danny Chung on the soundtrack.",
   "votes": 39179
  },
  {
   "id": 96487,
   "kind": "film",
   "title": "Days of Being Wild",
   "year": 1990,
   "runtime": 94,
   "rating": 7.4,
   "directors": [
    "Wong Kar-Wai"
   ],
   "cast": [
    "Leslie Cheung",
    "Maggie Cheung",
    "Andy Lau",
    "Carina Lau",
    "Rebecca Pan",
    "Jacky Cheung"
   ],
   "genres": [
    "Crime",
    "Drama",
    "Romance"
   ],
   "countries": [
    "Hong Kong"
   ],
   "synopsis": "Days of Being Wild is a 1990 Hong Kong drama film written and directed by Wong Kar-Wai.",
   "votes": 29214
  },
  {
   "id": 104335,
   "kind": "film",
   "title": "Ashes of Time",
   "year": 1994,
   "runtime": 100,
   "rating": 7.0,
   "directors": [
    "Wong Kar-Wai"
   ],
   "cast": [
    "Brigitte Lin",
    "Brigitte Lin",
    "Maggie Cheung",
    "Leslie Cheung",
    "Tony Leung Chiu-wai",
    "Jacky Cheung"
   ],
   "genres": [
    "Action",
    "Drama"
   ],
   "countries": [
    "Hong Kong"
   ],
   "synopsis": "Ashes of Time (東邪西毒) is a 1994 Hong Kong wuxia film written and directed by Wong Kar-wai, starring Leslie Cheung, Tony Leung Ka-fai, Brigitte Lin, Tony Leung Chiu-Wai, Carina Lau, Charlie Yeung, Jacky Cheung, and Maggie Cheung. The film serves as a backstory for some characters from the novel The Legend of the Condor Heroes by Jin Yong.",
   "votes": 18535
  },
  {
   "id": 92048,
   "kind": "film",
   "title": "As Tears Go By",
   "year": 1988,
   "runtime": 102,
   "rating": 7.0,
   "directors": [
    "Wong Kar-Wai"
   ],
   "cast": [
    "Andy Lau",
    "Maggie Cheung",
    "Jacky Cheung",
    "Alex Man",
    "Ronald Wong",
    "To-Hoi Kong"
   ],
   "genres": [
    "Crime",
    "Drama",
    "Romance"
   ],
   "countries": [
    "Hong Kong"
   ],
   "synopsis": "As Tears Go By is a 1988 Hong Kong action crime drama film starring Andy Lau, Maggie Cheung and Jacky Cheung. The film was the directorial debut of Wong Kar-wai, and was inspired by Martin Scorsese's Mean Streets. The central plot revolves around a small-time triad member trying to keep his friend out of trouble. The film was screened at the 1989 Cannes Film Festival, during International Critics' Week.",
   "votes": 14564
  }
 ],
 "playable": [
  {
   "id": 61676,
   "kind": "film",
   "title": "Night of the Living Dead",
   "year": 1968,
   "runtime": 96,
   "rating": 7.8,
   "directors": [
    "George A. Romero"
   ],
   "cast": [
    "Duane Jones",
    "Judith O'Dea",
    "Karl Hardman",
    "Marilyn Eastman",
    "Keith Wayne",
    "Judith Ridley"
   ],
   "genres": [
    "Horror",
    "Thriller"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Night of the Living Dead is a 1968 American zombie horror film directed, photographed, and edited by George A. Romero, written by Romero and John Russo, and produced by Russell W. Streiner and Karl Hardman.",
   "still": "night-of-the-living-dead",
   "votes": 153869
  },
  {
   "id": 15403,
   "kind": "film",
   "title": "Battleship Potemkin",
   "year": 1925,
   "runtime": 66,
   "rating": 7.9,
   "directors": [
    "Sergei Eisenstein"
   ],
   "cast": [
    "Aleksandr Antonov",
    "Vladimir Barskiy",
    "Grigoriy Aleksandrov",
    "Ivan Bobrov",
    "Mikhail Gomorov",
    "Aleksandr Levshin"
   ],
   "genres": [
    "Drama",
    "History",
    "Thriller"
   ],
   "countries": [
    "Soviet Union"
   ],
   "synopsis": "Battleship Potemkin is a 1925 Soviet silent epic film produced by Mosfilm. Directed and co-written by Sergei Eisenstein, it presents a dramatization of the mutiny that occurred in 1905 when the crew of the Russian battleship Potemkin rebelled against their officers.",
   "still": "battleship-potemkin",
   "votes": 65994
  },
  {
   "id": 37378,
   "kind": "film",
   "title": "Scarlet Street",
   "year": 1945,
   "runtime": 102,
   "rating": 7.7,
   "directors": [
    "Fritz Lang"
   ],
   "cast": [
    "Edward G. Robinson",
    "Joan Bennett",
    "Dan Duryea",
    "Margaret Lindsay",
    "Rosalind Ivan",
    "Jess Barker"
   ],
   "genres": [
    "Crime",
    "Drama",
    "Film-Noir"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Scarlet Street is a 1945 American film noir directed by Fritz Lang. The screenplay concerns two criminals who take advantage of a middle-aged painter in order to steal his artwork.",
   "still": "scarlet-street",
   "votes": 21857
  },
  {
   "id": 36965,
   "kind": "film",
   "title": "Detour",
   "year": 1945,
   "runtime": 66,
   "rating": 7.3,
   "directors": [
    "Edgar G. Ulmer"
   ],
   "cast": [
    "Tom Neal",
    "Ann Savage",
    "Claudia Drake",
    "Edmund MacDonald",
    "Tim Ryan",
    "Esther Howard"
   ],
   "genres": [
    "Crime",
    "Drama",
    "Film-Noir"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "Detour is a 1945 American independent film noir directed by Edgar G. Ulmer and starring Tom Neal and Ann Savage.",
   "still": "detour",
   "votes": 22661
  },
  {
   "id": 32007,
   "kind": "film",
   "title": "His Girl Friday",
   "year": 1940,
   "runtime": 92,
   "rating": 7.8,
   "directors": [
    "Howard Hawks"
   ],
   "cast": [
    "Cary Grant",
    "Rosalind Russell",
    "Ralph Bellamy",
    "Gene Lockhart",
    "Porter Hall",
    "Ernest Truex"
   ],
   "genres": [
    "Comedy",
    "Drama",
    "Romance"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "His Girl Friday is a 1940 American screwball comedy film directed by Howard Hawks, starring Cary Grant and Rosalind Russell and featuring Ralph Bellamy and Gene Lockhart. It was released by Columbia Pictures. The plot centers on a newspaper editor named Walter Burns who is about to lose his ace reporter and ex-wife, Hildy Johnson, newly engaged to another man.",
   "still": "his-girl-friday",
   "votes": 68988
  },
  {
   "id": 17659,
   "kind": "film",
   "title": "The General",
   "year": 1926,
   "runtime": 78,
   "rating": 8.1,
   "directors": [
    "Clyde Bruckman",
    "Buster Keaton"
   ],
   "cast": [
    "Buster Keaton",
    "Marion Mack",
    "Glen Cavender",
    "Jim Farley",
    "Frederick Vroom",
    "Frank Barnes"
   ],
   "genres": [
    "Action",
    "Adventure",
    "Comedy"
   ],
   "countries": [
    "United States"
   ],
   "synopsis": "The General is a 1926 American silent comedy film released by United Artists. It was inspired by the Great Locomotive Chase, a true story of an event that occurred during the American Civil War. The story was adapted from the 1889 memoir The Great Locomotive Chase by William Pittenger.",
   "still": "the-general",
   "votes": 106763
  },
  {
   "id": 20209,
   "kind": "film",
   "title": "Un chien andalou",
   "year": 1929,
   "runtime": 16,
   "rating": 7.6,
   "directors": [
    "Luis Buñuel"
   ],
   "cast": [
    "Pierre Batcheff",
    "Simone Mareuil",
    "Luis Buñuel",
    "Pancho Cossío",
    "Salvador Dalí",
    "Juan Esplandiu"
   ],
   "genres": [
    "Fantasy",
    "Horror",
    "Short"
   ],
   "countries": [
    "France"
   ],
   "synopsis": "Un Chien Andalou (French pronunciation: [œ̃ ʃjɛ̃ ɑ̃dalu], An Andalusian Dog) is a 1929 French silent short film directed, produced and edited by Luis Buñuel, who also co-wrote the screenplay with Salvador Dalí.",
   "still": "un-chien-andalou",
   "votes": 57373
  },
  {
   "id": 45904,
   "kind": "film",
   "title": "The Belles of St. Trinian's",
   "year": 1954,
   "runtime": 91,
   "rating": 6.7,
   "directors": [
    "Frank Launder"
   ],
   "cast": [
    "Alastair Sim",
    "Alastair Sim",
    "Joyce Grenfell",
    "George Cole",
    "Hermione Baddeley",
    "Betty Ann Davies"
   ],
   "genres": [
    "Comedy",
    "Family",
    "Romance"
   ],
   "countries": [
    "United Kingdom"
   ],
   "synopsis": "The Belles of St Trinian's is a 1954 British comedy film, directed by Frank Launder, co-written by Launder and Sidney Gilliat, and starring Alastair Sim, Joyce Grenfell, George Cole, Hermione Baddeley.",
   "still": "beat-the-devil",
   "votes": 3214
  }
 ],
 "genres": [
  "Drama",
  "Comedy",
  "Action",
  "Crime",
  "Romance",
  "Thriller",
  "Adventure",
  "Horror",
  "Mystery",
  "Fantasy",
  "Biography",
  "Sci-Fi",
  "Children",
  "Family",
  "Animation",
  "History",
  "Documentary",
  "Music"
 ],
 "countries": [
  "United States",
  "United Kingdom",
  "India",
  "France",
  "Germany",
  "Italy",
  "Canada",
  "Japan",
  "Spain",
  "Australia",
  "Turkey",
  "Sweden",
  "South Korea",
  "Belgium"
 ],
 "movements": [
  "Pre-Code Hollywood",
  "New Hollywood",
  "Australian New Wave",
  "Cinema Novo",
  "No Wave Cinema",
  "surrealism",
  "Dogme 95",
  "New German Cinema",
  "transgressive art",
  "surrealist film"
 ],
 "counts": {
  "films": 2357481,
  "series": 380845
 }
};
