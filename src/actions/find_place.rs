use crate::PlacesError;
use crate::actions::TextSearch;
use crate::data::{Location, LocationDefinition, Place, TextSearchQuery};

/// Finds the best match for a text: a one-result text search, biased to a 5 km circle around
/// `bias` when given.
#[derive(Debug, Clone, Copy, Default)]
pub struct FindPlace {
    search: TextSearch,
}

impl FindPlace {
    /// The action.
    pub fn new() -> Self {
        Self { search: TextSearch }
    }

    /// The best match, if any.
    ///
    /// # Errors
    ///
    /// Fails as [`TextSearch`] does.
    pub async fn execute(&self, text: &str, bias: Option<Location>) -> Result<Option<Place>, PlacesError> {
        let mut query = TextSearchQuery::new(text).take(1);
        if let Some(bias) = bias {
            query = query.prefer_in_area(LocationDefinition::circle(bias, 5000));
        }
        Ok(self.search.execute(query).await?.into_iter().next())
    }
}
