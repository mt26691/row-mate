//! Every kind of node that a tree may hold, with every label that it may have, from PostgreSQL 15 to 19. A kind or a label
//! that is not here means that the server knows something that we do not.
//!
//! A new version of PostgreSQL can add a line here only after somebody has looked at what the new part does, and with
//! it in `knowledge/proof/statement_tree.py`. A test compares the two.

macro_rules! labels {
    ($($label:ident)*) => {
        /// Named as the server names them, so that they can be found in its source.
        #[allow(non_camel_case_types)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub(crate) enum Label {
            $($label,)*
        }

        impl Label {
            pub fn name(self) -> &'static str {
                let name = match self {
                    $(Self::$label => stringify!($label),)*
                };
                // Some are words of Rust too.
                name.strip_prefix("r#").unwrap_or(name)
            }
        }
    };
}

macro_rules! kinds {
    ($($kind:ident: $($label:ident)*;)*) => {
        /// Named as the server names them.
        #[allow(clippy::upper_case_acronyms)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub(crate) enum Kind {
            $($kind,)*
        }

        impl Kind {
            #[cfg(test)]
            pub const ALL: &[Self] = &[$(Self::$kind,)*];

            pub fn named(name: &str) -> Option<Self> {
                match name {
                    $(stringify!($kind) => Some(Self::$kind),)*
                    _ => None,
                }
            }

            #[cfg(test)]
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$kind => stringify!($kind),)*
                }
            }

            /// What a node of this kind may have.
            pub fn labels(self) -> &'static [Label] {
                match self {
                    $(Self::$kind => &[$(Label::$label,)*],)*
                }
            }
        }
    };
}

labels! {
    absent_on_null action aggargtypes aggcollid aggdirectargs aggdistinct aggfilter aggfnoid aggkind agglevelsup aggno
    aggorder aggpresorted aggsplit aggstar aggtransno aggtranstype aggtype aggvariadic alias aliascolnames aliasname all
    arbiterElems arbiterWhere arg argisrow argnumber args array_collid array_typeid boolop booltesttype btype canSetTag
    cascaded casecollid casetype checkAsUser child cmptype coalescecollid coalescetype coerce coerceformat coercion
    coercionformat colCollations colMax colMin colTypes colTypmods colcollations coldefexprs colexprs collOid collation
    colnames cols coltypes coltypmods column_name colvalexprs commandType constbyval constcollid constisnull constlen
    constraint constraintDeps consttype consttypmod constvalue content convertformat copiedOrder cteList
    ctecolcollations ctecolnames ctecoltypes ctecoltypmods ctelevelsup ctematerialized ctename ctequery cterecursive
    cterefcount cycle_clause cycle_col_list cycle_mark_collation cycle_mark_column cycle_mark_default cycle_mark_neop
    cycle_mark_type cycle_mark_typmod cycle_mark_value cycle_path_column defresult distinctClause docexpr element_typeid
    elements elemexpr encoding endInRangeFunc endOffset eqop eref errorOnError exclRelIndex exclRelTlist expr
    exprBaseType extraUpdatedCols fieldnum format format_type formatted_expr frameOptions fromlist func
    funccolcollations funccolcount funccollid funccolnames funccoltypes funccoltypmods funcexpr funcformat funcid
    funcordinality funcparams funcresulttype funcretset functions functype funcvariadic groupClause groupClauses
    groupDistinct groupexprs groupingSets hasAggs hasDistinctOn hasForUpdate hasGroupRTE hasModifyingCTE hasRecursive
    hasRowSecurity hasSubLinks hasTargetSRFs hasWindowFuncs hashable hashfuncid havingQual ignore_nulls inFromCl
    inRangeAsc inRangeColl inRangeNullsFirst infercollid inferopclass inh inputcollid inputcollids insertedCols
    isNatural isReturn item_type join_using_alias joinaliasvars joinleftcols joinmergedcols joinrightcols jointree
    jointype kind larg largs lateral limitCount limitOffset limitOption list_end list_start location lockStrength lplan
    matchKind matched mergeActionList mergeJoinCondition mergeTargetRelation mergeUseOuterJoin minmaxcollid minmaxtype
    multidims name negfuncid notnulls ns_names ns_uris nulls_first nulltesttype omit_quotes onConflict onConflictSet
    onConflictWhere on_empty on_error op opcollid operName opfamilies opfuncid opno opnos opresulttype opretset
    orderClause ordinalitycol orig_query r#override paramcollid paramid paramkind paramtype paramtypmod partitionClause
    passing_names passing_values passingvalexprs path path_spec perminfoindex plan polname pushedDown qual quals
    querySource rarg rargs raw_expr rctype refassgnexpr refcollid refcontainertype refelemtype refexpr reflowerindexpr
    refname refrestype refs reftypmod refupperindexpr relabelformat relid relkind rellockmode relname repeatable
    requiredPerms resjunk resname resno resorigcol resorigtbl ressortgroupref result resultRelation resultcollid
    resulttype resulttypmod returning returningList returningNewAlias returningOldAlias reverse_sort rowMarks row_format
    row_typeid rowexpr rplan rtable rtekind rteperminfos rti rtindex runCondition search_breadth_first search_clause
    search_col_list search_seq_column securityQuals security_barrier selectedCols self_reference seqid setOperations
    sortClause sortop startInRangeFunc startOffset stmt_len stmt_location strength subLinkId subLinkType subquery
    subselect tablefunc tablesample targetList testexpr tleSortGroupRef tsmhandler r#type typeId typeMod typid typmod
    unique unique_keys updateColnos updatedCols useOr use_io_coercion use_json_coercion usingClause utilityStmt value
    values_lists varattno varattnosyn varcollid varlevelsup varno varnosyn varnullingrels varreturningtype vartype
    vartypmod waitPolicy winagg wincollid windowClause winfnoid winref winstar wintype withCheckOptions wrapper
}

kinds! {
    AGGREF: aggargtypes aggcollid aggdirectargs aggdistinct aggfilter aggfnoid aggkind agglevelsup aggno aggorder
        aggpresorted aggsplit aggstar aggtransno aggtranstype aggtype aggvariadic args inputcollid location;
    ALIAS: aliasname colnames;
    ARRAYCOERCEEXPR: arg coerceformat elemexpr location resultcollid resulttype resulttypmod;
    ARRAYEXPR: array_collid array_typeid element_typeid elements list_end list_start location multidims;
    BOOLEANTEST: arg booltesttype location;
    BOOLEXPR: args boolop location;
    CASEEXPR: arg args casecollid casetype defresult location;
    CASETESTEXPR: collation typeId typeMod;
    CASEWHEN: expr location result;
    COALESCEEXPR: args coalescecollid coalescetype location;
    COERCETODOMAIN: arg coercionformat location resultcollid resulttype resulttypmod;
    COERCEVIAIO: arg coerceformat location resultcollid resulttype;
    COLLATEEXPR: arg collOid location;
    COMMONTABLEEXPR: aliascolnames ctecolcollations ctecolnames ctecoltypes ctecoltypmods ctematerialized ctename
        ctequery cterecursive cterefcount cycle_clause location search_clause;
    CONST: constbyval constcollid constisnull constlen consttype consttypmod constvalue location;
    CONVERTROWTYPEEXPR: arg convertformat location resulttype;
    CTECYCLECLAUSE: cycle_col_list cycle_mark_collation cycle_mark_column cycle_mark_default cycle_mark_neop
        cycle_mark_type cycle_mark_typmod cycle_mark_value cycle_path_column location;
    CTESEARCHCLAUSE: location search_breadth_first search_col_list search_seq_column;
    DISTINCTEXPR: args inputcollid location opcollid opfuncid opno opresulttype opretset;
    FIELDSELECT: arg fieldnum resultcollid resulttype resulttypmod;
    FROMEXPR: fromlist quals;
    FUNCEXPR: args funccollid funcformat funcid funcresulttype funcretset funcvariadic inputcollid location;
    GROUPINGFUNC: agglevelsup args cols location refs;
    GROUPINGSET: content kind location;
    INFERENCEELEM: expr infercollid inferopclass;
    JOINEXPR: alias isNatural join_using_alias jointype larg quals rarg rtindex usingClause;
    JSONBEHAVIOR: btype coerce expr location;
    JSONCONSTRUCTOREXPR: absent_on_null args coercion format func location orig_query returning r#type unique;
    JSONEXPR: collation column_name format formatted_expr location omit_quotes on_empty on_error op passing_names
        passing_values path_spec returning use_io_coercion use_json_coercion wrapper;
    JSONFORMAT: encoding format_type location;
    JSONISPREDICATE: expr exprBaseType format item_type location unique_keys;
    JSONRETURNING: format typid typmod;
    JSONTABLEPATH: name value;
    JSONTABLEPATHSCAN: child colMax colMin errorOnError path;
    JSONTABLESIBLINGJOIN: lplan rplan;
    JSONVALUEEXPR: format formatted_expr raw_expr;
    MERGEACTION: commandType matchKind matched r#override qual targetList updateColnos;
    MINMAXEXPR: args inputcollid location minmaxcollid minmaxtype op;
    NAMEDARGEXPR: arg argnumber location name;
    NEXTVALUEEXPR: seqid typeId;
    NULLIFEXPR: args inputcollid location opcollid opfuncid opno opresulttype opretset;
    NULLTEST: arg argisrow location nulltesttype;
    ONCONFLICTEXPR: action arbiterElems arbiterWhere constraint exclRelIndex exclRelTlist lockStrength onConflictSet
        onConflictWhere;
    OPEXPR: args inputcollid location opcollid opfuncid opno opresulttype opretset;
    PARAM: location paramcollid paramid paramkind paramtype paramtypmod;
    QUERY: canSetTag commandType constraintDeps cteList distinctClause groupClause groupDistinct groupingSets hasAggs
        hasDistinctOn hasForUpdate hasGroupRTE hasModifyingCTE hasRecursive hasRowSecurity hasSubLinks hasTargetSRFs
        hasWindowFuncs havingQual isReturn jointree limitCount limitOffset limitOption mergeActionList
        mergeJoinCondition mergeTargetRelation mergeUseOuterJoin onConflict r#override querySource resultRelation
        returningList returningNewAlias returningOldAlias rowMarks rtable rteperminfos setOperations sortClause stmt_len
        stmt_location targetList utilityStmt windowClause withCheckOptions;
    RANGETBLENTRY: alias checkAsUser colcollations coltypes coltypmods ctelevelsup ctename eref extraUpdatedCols
        funcordinality functions groupexprs inFromCl inh insertedCols join_using_alias joinaliasvars joinleftcols
        joinmergedcols joinrightcols jointype lateral perminfoindex relid relkind rellockmode requiredPerms rtekind
        securityQuals security_barrier selectedCols self_reference subquery tablefunc tablesample updatedCols
        values_lists;
    RANGETBLFUNCTION: funccolcollations funccolcount funccolnames funccoltypes funccoltypmods funcexpr funcparams;
    RANGETBLREF: rtindex;
    RELABELTYPE: arg location relabelformat resultcollid resulttype resulttypmod;
    ROWCOMPAREEXPR: cmptype inputcollids largs opfamilies opnos rargs rctype;
    ROWMARKCLAUSE: pushedDown rti strength waitPolicy;
    ROWEXPR: args colnames location row_format row_typeid;
    RTEPERMISSIONINFO: checkAsUser inh insertedCols relid requiredPerms selectedCols updatedCols;
    SCALARARRAYOPEXPR: args hashfuncid inputcollid location negfuncid opfuncid opno useOr;
    SETOPERATIONSTMT: all colCollations colTypes colTypmods groupClauses larg op rarg;
    SORTGROUPCLAUSE: eqop hashable nulls_first reverse_sort sortop tleSortGroupRef;
    SQLVALUEFUNCTION: location op r#type typmod;
    SUBLINK: location operName subLinkId subLinkType subselect testexpr;
    SUBSCRIPTINGREF: refassgnexpr refcollid refcontainertype refelemtype refexpr reflowerindexpr refrestype reftypmod
        refupperindexpr;
    TABLEFUNC: colcollations coldefexprs colexprs colnames coltypes coltypmods colvalexprs docexpr functype location
        notnulls ns_names ns_uris ordinalitycol passingvalexprs plan rowexpr;
    TABLESAMPLECLAUSE: args repeatable tsmhandler;
    TARGETENTRY: expr resjunk resname resno resorigcol resorigtbl ressortgroupref;
    VAR: location varattno varattnosyn varcollid varlevelsup varno varnosyn varnullingrels varreturningtype vartype
        vartypmod;
    WINDOWCLAUSE: copiedOrder endInRangeFunc endOffset frameOptions inRangeAsc inRangeColl inRangeNullsFirst name
        orderClause partitionClause refname runCondition startInRangeFunc startOffset winref;
    WINDOWFUNC: aggfilter args ignore_nulls inputcollid location runCondition winagg wincollid winfnoid winref winstar
        wintype;
    WITHCHECKOPTION: cascaded kind polname qual relname;
}
